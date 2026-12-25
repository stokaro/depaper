//! The deletion of a file in a folder of a user.
//!
//! A scanner can put a new paper at the name of an old one at any moment, and a
//! network share can show the old one for a second after that. So nobody can look
//! at a name and then delete what is there. Instead, the file first gets a name
//! that only Depaper uses. Nobody puts another file there, and the system asks the
//! share again when the file is opened under the new name. Only then does Depaper
//! decide: the imported file goes, and every other one gets its name back.
//!
//! A server can stop between these steps. So the name of Depaper says which file
//! had to go and what its name was, and [`SourceFolder::finish`] needs nothing
//! else.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::thread::sleep;
use std::time::Duration;

use rustix::fs::{AtFlags, RenameFlags, Stat, fstat, linkat, renameat, renameat_with, unlinkat};
use rustix::io::Errno;
use uuid::Uuid;

use crate::rename::is_unsupported;
use crate::{Identity, SourceFolder};

/// How the names of Depaper begin. After it come a random part, the identity of
/// the file that has to go, and the name that the file had.
const OWN: &str = ".depaper_";

const RANDOM: usize = 8;

/// How many bytes a name can have. The second number is for encrypted folders
/// (eCryptfs), for example on a Synology.
const LONGEST: [usize; 2] = [255, 143];

/// How many names with a number a file can get if its own one is taken.
const NUMBERS: u32 = 9;

/// An SMB share can call a name taken for about a second after its file has gone.
const TRIES: u32 = 8;
const PAUSE: Duration = Duration::from_millis(200);

/// What has become of a file that had to go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removed {
    /// It is gone. Perhaps another server was faster.
    Gone,
    /// No file has the name. Perhaps only the share is away.
    Missing,
    /// Another file had the name. It stays, and this is its name now.
    Replaced(OsString),
    /// The size and the time are the same, and the number of the file is another
    /// one. Some file systems give a file a new number with a new name. The file
    /// stays, and this is its name now.
    Unclear(OsString),
    /// The caller still needs it. It has this name now.
    Needed(OsString),
}

/// The moments between the steps, for the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    Seen,
    Renamed,
    Compared,
    Linked,
}

/// How a file of macOS with more about another file begins (AppleDouble).
const COMPANION: [u8; 4] = [0, 5, 0x16, 7];

/// After an error, the rest does not happen, as if the server had stopped.
type At<'a> = &'a mut dyn FnMut(Moment) -> io::Result<()>;

/// The last question before the file goes. It has only the name of Depaper then.
type MayGo<'a> = &'a dyn Fn() -> bool;

/// Whether Depaper has given a file this name for the time of its deletion.
pub fn is_removal_name(name: &OsStr) -> bool {
    read(name).is_some()
}

fn own_name(name: &OsStr, identity: &Identity, longest: usize) -> OsString {
    let random = Uuid::new_v4().simple().to_string();
    let mut own = OsString::from(format!("{OWN}{}_{}_", &random[..RANDOM], identity.as_str()));
    own.push(with_addition(
        name,
        "",
        longest.saturating_sub(own.as_bytes().len()),
    ));
    own
}

fn read(own: &OsStr) -> Option<(Identity, &OsStr)> {
    let rest = own.as_bytes().strip_prefix(OWN.as_bytes())?;
    let mut parts = rest.splitn(3, |byte| *byte == b'_');
    let (random, identity, name) = (parts.next()?, parts.next()?, parts.next()?);
    let is_own = random.len() == RANDOM
        && random.iter().all(u8::is_ascii_hexdigit)
        && identity.contains(&b'-')
        && identity
            .iter()
            .all(|byte| byte.is_ascii_digit() || b"-.".contains(byte))
        && !name.is_empty();
    let identity = Identity::from_text(str::from_utf8(identity).ok()?);
    is_own.then_some((identity, OsStr::from_bytes(name)))
}

/// The name with something before its ending. A name that is too long loses the
/// end of the part before, and never its ending.
fn with_addition(name: &OsStr, addition: &str, longest: usize) -> OsString {
    let bytes = name.as_bytes();
    let dot = bytes.iter().rposition(|byte| *byte == b'.');
    let (stem, ending) = bytes.split_at(dot.unwrap_or(bytes.len()));
    let mut most = longest
        .saturating_sub(addition.len() + ending.len())
        .min(stem.len());
    // Some file systems refuse a name with a part of a character.
    if let Ok(stem) = str::from_utf8(stem) {
        most = stem.floor_char_boundary(most);
    }
    OsString::from_vec([&stem[..most], addition.as_bytes(), ending].concat())
}

fn numbered(name: &OsStr) -> impl Iterator<Item = OsString> + use<> {
    let name = name.to_owned();
    (1..=NUMBERS).map(move |number| with_addition(&name, &format!("-{number}"), LONGEST[0]))
}

impl SourceFolder {
    /// Deletes this file, and never another one that has its name now. After an
    /// error, the file has its name again, unless the folder does not even allow
    /// that. Then [`Self::finish`] does the rest.
    ///
    /// `may_go` is asked when the file has lost its name. If the caller has a copy
    /// of its own, it is still there then. If the file was this copy itself, it is
    /// not.
    ///
    /// Only a program that has the file open since before this call, and writes at
    /// the very last moment, can still lose what it writes.
    pub fn remove(
        &self,
        file: &OsStr,
        identity: &Identity,
        may_go: MayGo<'_>,
    ) -> io::Result<Removed> {
        self.remove_at(file, identity, may_go, &mut |_| Ok(()))
    }

    fn remove_at(
        &self,
        file: &OsStr,
        identity: &Identity,
        may_go: MayGo<'_>,
        at: At<'_>,
    ) -> io::Result<Removed> {
        // This look can be too old, but then the next one finds it out. It keeps
        // another file from losing its name for a moment.
        match self.identity(file)? {
            None => return Ok(Removed::Missing),
            Some(now) if now != *identity => return Ok(kept(&now, identity, file.into())),
            Some(_) => {}
        }
        at(Moment::Seen)?;
        let own = match self.take(file, identity) {
            Err(Errno::NOENT) => return Ok(Removed::Missing),
            own => own?,
        };
        at(Moment::Renamed)?;
        let removed = self.decide(&own, identity, file, may_go, at)?;
        if removed == Removed::Gone && self.is_free(file) {
            // It does no harm if this one stays.
            let _ = self.remove_companion(file);
        }
        Ok(removed)
    }

    /// macOS writes a second file beside this one on a network share, and nobody needs
    /// that one alone. A file of somebody else with such a name stays.
    fn remove_companion(&self, file: &OsStr) -> io::Result<()> {
        let mut companion = OsString::from("._");
        companion.push(file);
        let mut start = [0; COMPANION.len()];
        self.open_file(&companion)?.read_exact(&mut start)?;
        if start == COMPANION {
            unlinkat(&self.0, &companion, AtFlags::empty())?;
        }
        Ok(())
    }

    /// Whether the file with this name of Depaper has its own one again already. Then
    /// it loses the one of Depaper. This must not wait, because the import of the
    /// other name begins soon. It does no harm while another server works on it.
    pub fn is_back(&self, own: &OsStr) -> io::Result<bool> {
        let (_, name) = read(own).ok_or(io::ErrorKind::InvalidInput)?;
        let found = self.stat_of(own)?;
        let is_back = self.has_name_again(&found, name);
        if is_back {
            self.unlink(own)?;
        }
        Ok(is_back)
    }

    /// Finishes a deletion that a stopped server has begun. `own` is a name for
    /// which [`is_removal_name`] is true. Nothing is left to do after a result.
    ///
    /// The caller waits some time before that, because another server can work on
    /// this file. If two servers do the rest at once all the same, one of them
    /// finds the file gone, and nothing is lost.
    pub fn finish(&self, own: &OsStr, may_go: MayGo<'_>) -> io::Result<Removed> {
        let (identity, name) = read(own).ok_or(io::ErrorKind::InvalidInput)?;
        self.decide(own, &identity, name, may_go, &mut |_| Ok(()))
    }

    /// Gives the file a name of Depaper.
    fn take(&self, file: &OsStr, identity: &Identity) -> rustix::io::Result<OsString> {
        let mut result = Err(Errno::NAMETOOLONG);
        for longest in LONGEST {
            let own = own_name(file, identity, longest);
            result = renameat(&self.0, file, &self.0, &own).map(|()| own);
            if result != Err(Errno::NAMETOOLONG) {
                break;
            }
        }
        result
    }

    /// Deletes the file with the name of Depaper if it is the one that has to go.
    /// Every other one gets its name back.
    fn decide(
        &self,
        own: &OsStr,
        identity: &Identity,
        name: &OsStr,
        may_go: MayGo<'_>,
        at: At<'_>,
    ) -> io::Result<Removed> {
        // The file is closed again before it is deleted. Otherwise, NFS would keep
        // it under one more name.
        let found = match self.stat_of(own) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Removed::Gone),
            found => found,
        };
        at(Moment::Compared)?;
        let error = match &found {
            Ok(found) => {
                let now = Identity::of_stat(found);
                if now != *identity {
                    let name = self.give_back(own, name, Some(found), at)?;
                    return Ok(kept(&now, identity, name));
                }
                if !may_go() {
                    let name = self.give_back(own, name, Some(found), at)?;
                    return Ok(Removed::Needed(name));
                }
                match self.unlink(own) {
                    Ok(()) => return Ok(Removed::Gone),
                    Err(error) => error,
                }
            }
            // The imported file was a regular one, and Depaper could open it.
            Err(error) => io::Error::new(error.kind(), error.to_string()),
        };
        let back = self.give_back(own, name, found.as_ref().ok(), at)?;
        if back == name {
            return Err(error);
        }
        let back = back.display();
        Err(io::Error::new(
            error.kind(),
            format!("{error}; its name was taken, so it is {back:?} now"),
        ))
    }

    /// Opens the file, because a share tells the truth only then.
    fn stat_of(&self, file: &OsStr) -> io::Result<Stat> {
        Ok(fstat(self.open_file(file)?)?)
    }

    /// Nothing is there afterwards. It is no error if nothing was there before.
    fn unlink(&self, own: &OsStr) -> io::Result<()> {
        match unlinkat(&self.0, own, AtFlags::empty()) {
            Err(errno) if errno != Errno::NOENT => Err(errno.into()),
            _ => Ok(()),
        }
    }

    /// Gives a file its name back, or a free one if somebody has taken it, and
    /// never overwrites a file. The result is the name that it has now.
    fn give_back(
        &self,
        own: &OsStr,
        name: &OsStr,
        found: Option<&Stat>,
        at: At<'_>,
    ) -> io::Result<OsString> {
        let (mut tries, mut has_links) = (0, false);
        let mut names = numbered(name);
        let mut next = name.to_owned();
        loop {
            let moved = match has_links {
                false => self.rename_to(own, &next)?,
                true => self.link_to(own, &next, at)?,
            };
            match moved {
                Moved::Yes => return Ok(next),
                Moved::Taken => {}
                Moved::Impossible if has_links => break,
                Moved::Impossible => {
                    // This way can leave two names after an interruption. The next
                    // start knows only the one that `own` has in it, and that one
                    // can be shorter.
                    has_links = true;
                    next = read(own).map_or(name, |(_, name)| name).to_owned();
                    names = numbered(&next);
                    continue;
                }
            }
            if found.is_some_and(|found| self.has_name_again(found, name)) {
                self.unlink(own)?;
                return Ok(name.into());
            }
            if tries < TRIES && self.is_free(&next) {
                tries += 1;
                sleep(PAUSE);
                continue;
            }
            match names.next() {
                Some(name) => next = name,
                None => break,
            }
        }
        // Nobody else can have this name, so it needs no help from the system.
        let random = Uuid::new_v4().simple().to_string();
        let free = with_addition(name, &format!("-{}", &random[..12]), LONGEST[1]);
        match renameat(&self.0, own, &self.0, &free) {
            // Another server has done it.
            Err(Errno::NOENT) => Ok(name.into()),
            done => Ok(done.map(|()| free)?),
        }
    }

    fn rename_to(&self, own: &OsStr, name: &OsStr) -> io::Result<Moved> {
        match renameat_with(&self.0, own, &self.0, name, RenameFlags::NOREPLACE) {
            // Without a file, another server has done it.
            Ok(()) | Err(Errno::NOENT) => Ok(Moved::Yes),
            Err(Errno::EXIST) => Ok(Moved::Taken),
            // NFS and some FUSE file systems cannot do it in one step.
            Err(errno) if is_unsupported(errno) => Ok(Moved::Impossible),
            Err(errno) => Err(errno.into()),
        }
    }

    /// After an interruption, the file has both names.
    fn link_to(&self, own: &OsStr, name: &OsStr, at: At<'_>) -> io::Result<Moved> {
        match linkat(&self.0, own, &self.0, name, AtFlags::empty()) {
            Err(Errno::EXIST) => return Ok(Moved::Taken),
            Err(Errno::NOENT) => return Ok(Moved::Yes),
            // Not every file system has links, and Linux refuses them for the file
            // of another user.
            Err(_) => return Ok(Moved::Impossible),
            Ok(()) => {}
        }
        at(Moment::Linked)?;
        self.unlink(own).map(|()| Moved::Yes)
    }

    /// Whether nothing has this name.
    fn is_free(&self, name: &OsStr) -> bool {
        let found = self.open_file(name);
        found.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    /// Whether the file with the name of Depaper has one of the names that
    /// [`Self::give_back`] gives. Another program can have made a link of its own
    /// for a moment, so no other name counts.
    fn has_name_again(&self, found: &Stat, name: &OsStr) -> bool {
        let identity = Identity::of_stat(found);
        let is_it = |name: &OsStr| {
            let other = self.stat_of(name);
            other.is_ok_and(|other| Identity::of_stat(&other) == identity)
        };
        found.st_nlink > 1 && (is_it(name) || numbered(name).any(|name| is_it(&name)))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Moved {
    Yes,
    /// Something has the name.
    Taken,
    /// The file system can do it only over another file.
    Impossible,
}

fn kept(now: &Identity, identity: &Identity, name: OsString) -> Removed {
    match now.size_and_time() == identity.size_and_time() {
        true => Removed::Unclear(name),
        false => Removed::Replaced(name),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use tempfile::TempDir;

    use super::*;

    /// A name, and what somebody does with the files.
    type Case = (&'static str, fn(&Test));

    const NAME: &str = "scan.pdf";
    const IMPORTED: &str = "imported";
    const NEW: &str = "a new paper";
    const NEWER: &str = "one more paper";

    struct Test {
        place: TempDir,
        folder: SourceFolder,
        imported: Identity,
    }

    impl Test {
        fn new(name: &str) -> Self {
            let place = tempfile::tempdir().unwrap();
            let folder = SourceFolder::open(place.path(), "".as_ref()).unwrap();
            fs::write(place.path().join(name), IMPORTED).unwrap();
            let imported = folder.identity(name.as_ref()).unwrap().unwrap();
            Self {
                place,
                folder,
                imported,
            }
        }

        fn path(&self, name: impl AsRef<Path>) -> std::path::PathBuf {
            self.place.path().join(name)
        }

        /// As a scanner that writes to another name first.
        fn put(&self, name: &str, content: &str) {
            fs::write(self.path("scan.tmp"), content).unwrap();
            fs::rename(self.path("scan.tmp"), self.path(name)).unwrap();
        }

        /// The names in the folder with their content, without the names of
        /// Depaper.
        fn visible(&self) -> Vec<(String, String)> {
            let (visible, _) = self.all();
            visible
        }

        fn all(&self) -> (Vec<(String, String)>, Vec<OsString>) {
            let (mut visible, mut own) = (Vec::new(), Vec::new());
            for entry in fs::read_dir(self.place.path()).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name();
                match is_removal_name(&name) {
                    true => own.push(name),
                    false => visible.push((
                        name.into_string().unwrap(),
                        fs::read_to_string(entry.path()).unwrap(),
                    )),
                }
            }
            visible.sort_unstable();
            (visible, own)
        }

        fn remove(&self, at: At<'_>) -> io::Result<Removed> {
            self.folder
                .remove_at(NAME.as_ref(), &self.imported, &|| true, at)
        }

        /// The only file with a name of Depaper.
        fn own(&self) -> OsString {
            let (_, mut own) = self.all();
            assert_eq!(own.len(), 1);
            own.remove(0)
        }

        fn finish(&self) -> Removed {
            self.folder.finish(&self.own(), &|| true).unwrap()
        }
    }

    fn named(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let files = files.iter().copied();
        files
            .map(|(name, text)| (name.into(), text.into()))
            .collect()
    }

    fn stop() -> io::Error {
        io::Error::other("the server stops here")
    }

    #[test]
    fn a_new_paper_stays_at_whatever_moment_it_comes() {
        let written: [Case; 3] = [
            ("renamed", |test| test.put(NAME, NEW)),
            ("written again", |test| {
                let _ = fs::remove_file(test.path(NAME));
                fs::write(test.path(NAME), NEW).unwrap();
            }),
            ("written into", |test| {
                fs::write(test.path(NAME), NEW).unwrap();
            }),
        ];
        for (how, write) in written {
            for moment in [Moment::Seen, Moment::Renamed, Moment::Compared] {
                let test = Test::new(NAME);
                let removed = test
                    .remove(&mut |now| {
                        if now == moment {
                            write(&test);
                        }
                        Ok(())
                    })
                    .unwrap();
                let expected = match moment {
                    Moment::Seen => Removed::Replaced(NAME.into()),
                    _ => Removed::Gone,
                };
                assert_eq!(removed, expected, "{how} {moment:?}");
                let (visible, own) = test.all();
                assert_eq!(visible, named(&[(NAME, NEW)]), "{how} {moment:?}");
                assert!(own.is_empty(), "{how} {moment:?}");
            }
        }
    }

    #[test]
    fn a_file_that_grows_after_the_new_name_stays() {
        let test = Test::new(NAME);
        let mut open = File::options().append(true).open(test.path(NAME)).unwrap();
        let removed = test.remove(&mut |now| {
            if now == Moment::Renamed {
                open.write_all(b", page 2").unwrap();
            }
            Ok(())
        });
        assert_eq!(removed.unwrap(), Removed::Replaced(NAME.into()));
        assert_eq!(test.visible(), named(&[(NAME, "imported, page 2")]));
    }

    #[test]
    fn a_taken_name_is_never_overwritten() {
        let test = Test::new(NAME);
        fs::write(test.path("scan-1.pdf"), "of somebody").unwrap();
        let removed = test.remove(&mut |now| {
            match now {
                Moment::Seen => test.put(NAME, NEW),
                Moment::Compared => test.put(NAME, NEWER),
                _ => {}
            }
            Ok(())
        });
        assert_eq!(removed.unwrap(), Removed::Replaced("scan-2.pdf".into()));
        let all = [
            ("scan-1.pdf", "of somebody"),
            ("scan-2.pdf", NEW),
            (NAME, NEWER),
        ];
        assert_eq!(test.visible(), named(&all));
    }

    /// The server does not come to the rest, and the next one knows nothing but
    /// the name.
    #[test]
    fn the_next_start_finishes_every_deletion() {
        for moment in [Moment::Renamed, Moment::Compared] {
            for (is_replaced, is_taken) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                let test = Test::new(NAME);
                let stopped = test.remove(&mut |now| {
                    if now == Moment::Seen && is_replaced {
                        test.put(NAME, NEW);
                    }
                    if now == moment {
                        return Err(stop());
                    }
                    Ok(())
                });
                assert!(stopped.is_err());
                if is_taken {
                    test.put(NAME, NEWER);
                }
                assert!(!test.folder.is_back(&test.own()).unwrap());
                let (removed, visible) = match (is_replaced, is_taken) {
                    (false, false) => (Removed::Gone, vec![]),
                    (false, true) => (Removed::Gone, vec![(NAME, NEWER)]),
                    (true, false) => (Removed::Replaced(NAME.into()), vec![(NAME, NEW)]),
                    (true, true) => (
                        Removed::Replaced("scan-1.pdf".into()),
                        vec![("scan-1.pdf", NEW), (NAME, NEWER)],
                    ),
                };
                assert_eq!(test.finish(), removed, "{moment:?}");
                assert_eq!(test.visible(), named(&visible), "{moment:?}");
            }
        }
    }

    /// Without `RENAME_NOREPLACE`, a file has two names for a moment.
    #[test]
    fn a_file_with_two_names_loses_only_the_one_of_depaper() {
        for is_replaced in [false, true] {
            let test = Test::new(NAME);
            let own = test.folder.take(NAME.as_ref(), &test.imported).unwrap();
            if is_replaced {
                fs::write(test.path(&own), NEW).unwrap();
            }
            let content = fs::read_to_string(test.path(&own)).unwrap();
            let linked = test.folder.link_to(&own, NAME.as_ref(), &mut |now| {
                assert_eq!(now, Moment::Linked);
                Err(stop())
            });
            assert!(linked.is_err());
            assert_eq!(test.own(), own);
            // This cannot wait, because the import of the visible name begins soon.
            assert!(test.folder.is_back(&own).unwrap());
            assert_eq!(test.all(), (named(&[(NAME, &content)]), vec![]));
        }
    }

    /// Some programs give a file its last name with a link, and then take the
    /// first name away.
    #[test]
    fn a_link_of_another_program_does_not_count() {
        let test = Test::new(NAME);
        let removed = test.remove(&mut |now| {
            if now == Moment::Seen {
                fs::write(test.path("upload.pdf"), NEW).unwrap();
                fs::remove_file(test.path(NAME)).unwrap();
                fs::hard_link(test.path("upload.pdf"), test.path(NAME)).unwrap();
            }
            match now {
                Moment::Compared => Err(stop()),
                _ => Ok(()),
            }
        });
        assert!(removed.is_err());
        assert!(!test.folder.is_back(&test.own()).unwrap());
        assert_eq!(test.finish(), Removed::Replaced(NAME.into()));
        fs::remove_file(test.path("upload.pdf")).unwrap();
        assert_eq!(test.visible(), named(&[(NAME, NEW)]));
    }

    #[test]
    fn a_link_never_overwrites_a_file() {
        let test = Test::new(NAME);
        let own = test.folder.take(NAME.as_ref(), &test.imported).unwrap();
        fs::write(test.path(NAME), NEW).unwrap();
        let at: At<'_> = &mut |_| Ok(());
        let linked = test.folder.link_to(&own, NAME.as_ref(), at).unwrap();
        assert_eq!(linked, Moved::Taken);
        let linked = test.folder.link_to(&own, "free.pdf".as_ref(), at).unwrap();
        assert_eq!(linked, Moved::Yes);
        let all = named(&[("free.pdf", IMPORTED), (NAME, NEW)]);
        assert_eq!(test.all(), (all, vec![]));
    }

    #[test]
    fn what_is_no_file_gets_its_name_back() {
        let test = Test::new(NAME);
        let removed = test.remove(&mut |now| {
            if now == Moment::Seen {
                fs::remove_file(test.path(NAME)).unwrap();
                symlink("nowhere", test.path(NAME)).unwrap();
            }
            Ok(())
        });
        assert_eq!(removed.unwrap_err().to_string(), "it is a link");
        assert!(fs::symlink_metadata(test.path(NAME)).unwrap().is_symlink());
        assert_eq!(test.remove(&mut |_| Ok(())).unwrap(), Removed::Missing);

        let test = Test::new(NAME);
        let removed = test.remove(&mut |now| {
            if now == Moment::Seen {
                fs::remove_file(test.path(NAME)).unwrap();
                fs::create_dir_all(test.path("scan.pdf/pages")).unwrap();
            }
            Ok(())
        });
        assert!(removed.is_err());
        assert!(test.path("scan.pdf/pages").is_dir());
    }

    /// Such a file can be the imported one on some file systems, so the next look
    /// has to compare the content.
    #[test]
    fn a_new_number_alone_is_a_doubt() {
        let test = Test::new(NAME);
        let imported = test.imported.as_str();
        let other = format!("1{imported}");
        let removed = test
            .folder
            .remove(NAME.as_ref(), &Identity::from_text(&other), &|| true);
        assert_eq!(removed.unwrap(), Removed::Unclear(NAME.into()));
        assert_eq!(test.visible(), named(&[(NAME, IMPORTED)]));
    }

    /// The settings lead Depaper to its own files, and the file to delete is the
    /// one that the archive has.
    #[test]
    fn a_file_that_the_caller_misses_gets_its_name_back() {
        let test = Test::new(NAME);
        let has_copy = || test.path(NAME).exists();
        let remove = || test.folder.remove(NAME.as_ref(), &test.imported, &has_copy);
        assert_eq!(remove().unwrap(), Removed::Needed(NAME.into()));
        assert_eq!(test.all(), (named(&[(NAME, IMPORTED)]), vec![]));

        let own = test.folder.take(NAME.as_ref(), &test.imported).unwrap();
        let finished = test.folder.finish(&own, &has_copy).unwrap();
        assert_eq!(finished, Removed::Needed(NAME.into()));
        assert_eq!(test.all(), (named(&[(NAME, IMPORTED)]), vec![]));
    }

    #[test]
    fn a_companion_goes_only_with_the_last_file_of_its_name() {
        let companion = [&COMPANION[..], b"more"].concat();
        for (is_replaced, content, stays) in [
            (false, &companion[..], false),
            (true, &companion, true),
            // It is the letter of somebody.
            (false, b"letter", true),
            (false, b"", true),
        ] {
            let test = Test::new(NAME);
            fs::write(test.path("._scan.pdf"), content).unwrap();
            let removed = test.remove(&mut |now| {
                if now == Moment::Renamed && is_replaced {
                    test.put(NAME, NEW);
                }
                Ok(())
            });
            assert_eq!(removed.unwrap(), Removed::Gone);
            assert_eq!(test.path("._scan.pdf").exists(), stays, "{content:?}");
        }
    }

    #[test]
    fn the_longest_names_work_too() {
        // 251 bytes and an ending. One of the two is cut inside of a character.
        for stem in ["x".to_owned() + &"ä".repeat(125), "ä".repeat(125) + "x"] {
            let name = stem.clone() + ".pdf";
            assert_eq!(name.len(), 255);
            let test = Test::new(&name);
            let remove = |at: At<'_>| {
                let imported = test.folder.identity(name.as_ref()).unwrap().unwrap();
                test.folder
                    .remove_at(name.as_ref(), &imported, &|| true, at)
            };
            let removed = remove(&mut |now| {
                if now == Moment::Seen {
                    test.put(&name, NEW);
                }
                Ok(())
            });
            assert_eq!(removed.unwrap(), Removed::Replaced(name.clone().into()));
            assert_eq!(test.visible(), named(&[(&name, NEW)]));

            let stopped = remove(&mut |now| match now {
                Moment::Seen => {
                    test.put(&name, NEWER);
                    Ok(())
                }
                Moment::Renamed => Err(stop()),
                _ => Ok(()),
            });
            assert!(stopped.is_err());
            assert!(test.own().len() <= 255);
            let Removed::Replaced(back) = test.finish() else {
                panic!("another file")
            };
            let back = back.into_string().unwrap();
            let cut = back.strip_suffix(".pdf").unwrap();
            assert!(cut.len() > 100 && stem.starts_with(cut), "{back}");
            assert_eq!(test.visible(), named(&[(&back, NEWER)]));
        }
    }

    #[test]
    fn a_name_of_depaper_says_everything() {
        let identity = Identity::from_text("7-10--5.000000001");
        let latin = OsStr::from_bytes(b"M\xfcller_1.pdf");
        for name in [
            NAME.as_ref(),
            latin,
            OsStr::new("no ending"),
            OsStr::new(".pdf"),
        ] {
            let own = own_name(name, &identity, LONGEST[1]);
            assert_eq!(read(&own), Some((identity.clone(), name)));
        }
        // A later version has to know it too.
        let known = ".depaper_0f0f0f0f_7-10-5.000000001_scan.pdf";
        assert!(is_removal_name(known.as_ref()));
        for name in [
            NAME,
            ".depaper",
            ".depaper_scan.pdf",
            ".depaper_0f0f0f0f_7-10-5.000000001_",
            ".depaper_0f0f0f0f_draft_scan.pdf",
            ".depaper_my_1-2_scan.pdf",
        ] {
            assert!(!is_removal_name(name.as_ref()), "{name}");
        }
        assert_eq!(with_addition(".pdf".as_ref(), "-1", 255), "-1.pdf");
        assert_eq!(with_addition("ab.pdf".as_ref(), "-1", 7), "a-1.pdf");
        assert_eq!(with_addition("ab".as_ref(), "-1", 7), "ab-1");
    }
}
