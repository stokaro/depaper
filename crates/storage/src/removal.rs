//! The deletion of a file in a folder of a user.
//!
//! A scanner can put a new paper at the name of an old one at any moment, and a
//! network share can show the old one for a second after that. So nobody can look
//! at a name and then delete what is there. Instead, the file first gets a name
//! that only Depaper uses. Nobody puts another file there, and the system asks the
//! share again when the file is opened under the new name. Only then does Depaper
//! decide: the imported file goes, and every other one gets its name back.
//!
//! The number, the size and the time of a file say which one it is. Some file
//! systems give a file another number or another time with its new name, for example
//! rclone. Then the content decides.
//!
//! A server can stop between these steps. So the name of Depaper says which file
//! had to go and what its name was, and [`SourceFolder::unfinished`] finds it again.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::thread::sleep;
use std::time::Duration;

use rustix::fs::{
    AtFlags, RenameFlags, Stat, fstat, linkat, renameat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use uuid::Uuid;

use crate::checksum::{CopyError, copy};
use crate::rename::is_unsupported;
use crate::{Identity, SourceFolder};

/// How the names of Depaper begin. After it come a random part, the identity of
/// the file that has to go, and the name that the file had.
const OWN: &str = ".depaper_";

/// What stands in a visible name that Depaper had to invent, before its random part.
const INVENTED: &str = "-depaper-";

const RANDOM: usize = 8;

/// How many bytes a name can have. The second number is for encrypted folders
/// (eCryptfs), for example on a Synology.
const LONGEST: [usize; 2] = [255, 143];

/// How many names with a number a file can get if its own one is taken.
const NUMBERS: u32 = 9;

/// An SMB share can call a name taken for about a second after its file has gone.
const TRIES: u32 = 8;
const PAUSE: Duration = Duration::from_millis(200);

/// The file that has to go, as its import has seen it.
#[derive(Clone, Copy, Debug)]
pub struct Imported<'a> {
    pub identity: &'a Identity,
    /// The SHA-256 of its content, as the database has it.
    pub checksum: &'a str,
}

/// What has become of a file that had to go.
#[derive(Debug)]
pub enum Removed {
    /// It is gone. Perhaps another server was faster.
    Gone,
    /// No file has the name. Perhaps only the share is away.
    Missing,
    /// Another file had the name. It stays, and this is its name now.
    Replaced(OsString),
    /// It is the one that had to go, and it stays with this name.
    ///
    /// The system cannot always give the old name back without a danger for other
    /// files. Then this is still the name of Depaper. The caller has to note the name
    /// that [`invented_name`] gives, and to call [`SourceFolder::name_again`] after
    /// that. In the other order, nobody would know the file after an interruption.
    Stays(Why, OsString),
}

/// Why the file stays.
#[derive(Debug)]
pub enum Why {
    /// The caller still needs it.
    Needed,
    /// The content is the imported one, and something changes the file at this moment.
    Changes,
    Failed(io::Error),
}

/// What a file is that has the name of the imported one.
enum Found {
    Imported(Stat),
    Another(Stat),
    /// The content was right, and it is another file now.
    Changes(Stat),
}

/// The moments between the steps, for the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    /// The content was compared, and not yet whether the file is still the same.
    Read,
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

/// The identity that the file had before it got this name of Depaper.
pub fn removal_identity(own: &OsStr) -> Option<Identity> {
    read(own).map(|(identity, _)| identity)
}

/// The visible name for a file with this name of Depaper that cannot get its old one
/// back. Nobody else gives such a name. It is always the same one, so two servers
/// cannot disagree about it, and a file that gets it again and again keeps it.
pub fn invented_name(own: &OsStr) -> Option<OsString> {
    let (random, _, name) = parts(own)?;
    Some(with_addition(
        name,
        &format!("{INVENTED}{random}"),
        LONGEST[1],
    ))
}

/// The random part of an invented name, and the name without the addition.
fn read_invented(name: &OsStr) -> Option<(&str, OsString)> {
    let (stem, ending) = split(name);
    let (stem, random) = stem.split_at_checked(stem.len().checked_sub(RANDOM)?)?;
    let stem = stem.strip_suffix(INVENTED.as_bytes())?;
    let random = str::from_utf8(random).ok().filter(|text| is_random(text))?;
    let old = OsString::from_vec([stem, ending].concat());
    (!old.is_empty()).then_some((random, old))
}

fn is_random(text: &str) -> bool {
    text.len() == RANDOM && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn own_name(name: &OsStr, identity: &Identity, longest: usize) -> OsString {
    let new = Uuid::new_v4().simple().to_string();
    let invented = read_invented(name);
    let (random, name) = match &invented {
        Some((random, old)) => (*random, old.as_os_str()),
        None => (&new[..RANDOM], name),
    };
    let mut own = OsString::from(format!("{OWN}{random}_{}_", identity.as_str()));
    own.push(shortened(name, own.len(), longest));
    own
}

/// The part of the old name that fits into a name of Depaper.
fn shortened(name: &OsStr, start: usize, longest: usize) -> OsString {
    with_addition(name, "", longest.saturating_sub(start))
}

fn read(own: &OsStr) -> Option<(Identity, &OsStr)> {
    parts(own).map(|(_, identity, name)| (identity, name))
}

/// The random part, the identity and the old name.
fn parts(own: &OsStr) -> Option<(&str, Identity, &OsStr)> {
    let rest = own.as_bytes().strip_prefix(OWN.as_bytes())?;
    let mut parts = rest.splitn(3, |byte| *byte == b'_');
    let (random, identity, name) = (parts.next()?, parts.next()?, parts.next()?);
    let random = str::from_utf8(random).ok()?;
    let is_own = is_random(random)
        && identity.contains(&b'-')
        && identity
            .iter()
            .all(|byte| byte.is_ascii_digit() || b"-.".contains(byte))
        && !name.is_empty();
    let identity = Identity::from_text(str::from_utf8(identity).ok()?);
    is_own.then_some((random, identity, OsStr::from_bytes(name)))
}

/// The name in two parts. The second one is its ending, with the dot.
fn split(name: &OsStr) -> (&[u8], &[u8]) {
    let bytes = name.as_bytes();
    let dot = bytes.iter().rposition(|byte| *byte == b'.');
    bytes.split_at(dot.unwrap_or(bytes.len()))
}

/// The name with something before its ending. A name that is too long loses the
/// end of the part before, and never its ending.
fn with_addition(name: &OsStr, addition: &str, longest: usize) -> OsString {
    let (stem, ending) = split(name);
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
    /// error, nothing has changed.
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
        imported: Imported<'_>,
        may_go: MayGo<'_>,
    ) -> io::Result<Removed> {
        self.remove_at(file, imported, may_go, &mut |_| Ok(()))
    }

    fn remove_at(
        &self,
        file: &OsStr,
        imported: Imported<'_>,
        may_go: MayGo<'_>,
        at: At<'_>,
    ) -> io::Result<Removed> {
        // This look can be too old, but then the next one finds it out. It keeps
        // another file from losing its name for a moment.
        match self.identity(file)? {
            None => return Ok(Removed::Missing),
            Some(now) if now == *imported.identity => {}
            Some(_) => match self.compare(file, imported, at) {
                Ok(Found::Imported(_)) => {}
                Ok(Found::Another(_)) => return Ok(Removed::Replaced(file.into())),
                Ok(Found::Changes(_)) => return Ok(Removed::Stays(Why::Changes, file.into())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Ok(Removed::Missing);
                }
                Err(error) => return Err(error),
            },
        }
        at(Moment::Seen)?;
        let own = match self.take(file, imported.identity) {
            Err(Errno::NOENT) => return Ok(Removed::Missing),
            own => own?,
        };
        at(Moment::Renamed)?;
        let removed = self.decide(&own, file, imported, may_go, at)?;
        if matches!(removed, Removed::Gone) && self.is_free(file) {
            // It does no harm if this one stays.
            let _ = self.remove_companion(file);
        }
        Ok(removed)
    }

    /// Finds out which file has this name. It reads the content only if the size is
    /// right and the number or the time is not.
    fn compare(&self, file: &OsStr, imported: Imported<'_>, at: At<'_>) -> io::Result<Found> {
        // The file is closed again before anybody deletes it. Otherwise, NFS would
        // keep it under one more name.
        self.ask_again(file);
        let mut content = self.open_file(file)?;
        // A share tells the truth only about an open file.
        let found = fstat(&content)?;
        let now = Identity::of_stat(&found);
        if now == *imported.identity {
            return Ok(Found::Imported(found));
        }
        if !now.has_size_of(imported.identity) {
            return Ok(Found::Another(found));
        }
        let read = copy(&mut content, &mut io::sink());
        let read = read.map_err(|(CopyError::Read(error) | CopyError::Write(error))| error)?;
        at(Moment::Read)?;
        Ok(match read.sha256 == imported.checksum {
            false => Found::Another(found),
            // An open file is always the same one, but rclone can change its number.
            true if Identity::of_stat(&fstat(&content)?).size_and_time() != now.size_and_time() => {
                Found::Changes(found)
            }
            true => Found::Imported(found),
        })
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
    ///
    /// A file with one name is not opened. On FUSE, that can wait until somebody else
    /// has read the file.
    pub fn is_back(&self, own: &OsStr) -> io::Result<bool> {
        let (_, name) = read(own).ok_or(io::ErrorKind::InvalidInput)?;
        if statat(&self.0, own, AtFlags::SYMLINK_NOFOLLOW)?.st_nlink < 2 {
            return Ok(false);
        }
        let found = self.stat_of(own)?;
        let is_back = self.has_name_again(&found, name);
        if is_back {
            self.unlink(own)?;
        }
        Ok(is_back)
    }

    /// Finds the file that has lost this name for its deletion, because a server has
    /// stopped then, or because it had an error. This reads the names in the folder.
    pub fn unfinished(&self, name: &OsStr, identity: &Identity) -> io::Result<Option<OsString>> {
        let is_invented = read_invented(name).is_some();
        let belongs = |own: &OsStr| {
            if is_invented {
                return invented_name(own).is_some_and(|invented| invented == name);
            }
            read(own).is_some_and(|(then, old)| {
                let start = own.len() - old.len();
                let is_old = |longest| shortened(name, start, longest) == old;
                then == *identity && LONGEST.into_iter().any(is_old)
            })
        };
        let mut found = None;
        self.each(|own, _| {
            if belongs(&own) {
                found = Some(own);
            }
        })?;
        Ok(found)
    }

    /// Finishes a deletion that a stopped server has begun. `own` is the name of
    /// Depaper, and `name` the one that the file gets if it stays.
    ///
    /// If two servers do this at once, one of them finds the file gone, and nothing is
    /// lost.
    pub fn finish(
        &self,
        own: &OsStr,
        name: &OsStr,
        imported: Imported<'_>,
        may_go: MayGo<'_>,
    ) -> io::Result<Removed> {
        self.decide(own, name, imported, may_go, &mut |_| Ok(()))
    }

    /// Gives a file its name back that nobody has to delete. The result is the name
    /// that it has now.
    pub fn release(&self, own: &OsStr) -> io::Result<OsString> {
        let (_, name) = read(own).ok_or(io::ErrorKind::InvalidInput)?;
        let found = self.stat_of(own).ok();
        self.give_back(own, name, true, found.as_ref(), &mut |_| Ok(()))?
            .map_or_else(|| self.name_again(own), Ok)
    }

    /// Gives the file with this name of Depaper its [`invented_name`]. The system does
    /// not have to help, because nobody else gives this name.
    pub fn name_again(&self, own: &OsStr) -> io::Result<OsString> {
        let name = invented_name(own).ok_or(io::ErrorKind::InvalidInput)?;
        if !self.is_free(&name) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("the name {name:?} is taken"),
            ));
        }
        match renameat(&self.0, own, &self.0, &name) {
            // Another server has done it.
            Ok(()) | Err(Errno::NOENT) => Ok(name),
            Err(errno) => Err(errno.into()),
        }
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
        name: &OsStr,
        imported: Imported<'_>,
        may_go: MayGo<'_>,
        at: At<'_>,
    ) -> io::Result<Removed> {
        let found = self.compare(own, imported, at);
        at(Moment::Compared)?;
        let (why, found) = match found {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Removed::Gone),
            // The imported file was a regular one, and Depaper could open it. All the
            // same, nobody knows whether this is another one.
            Err(error) => (Why::Failed(error), None),
            Ok(Found::Another(found)) => {
                let name = self.give_back(own, name, true, Some(&found), at)?;
                let name = name.map_or_else(|| self.name_again(own), Ok)?;
                return Ok(Removed::Replaced(name));
            }
            Ok(Found::Changes(found)) => (Why::Changes, Some(found)),
            Ok(Found::Imported(found)) if !may_go() => (Why::Needed, Some(found)),
            Ok(Found::Imported(found)) => match self.unlink(own) {
                Ok(()) => return Ok(Removed::Gone),
                Err(error) => (Why::Failed(error), Some(found)),
            },
        };
        Ok(match self.give_back(own, name, false, found.as_ref(), at) {
            Ok(name) => Removed::Stays(why, name.unwrap_or_else(|| own.into())),
            // The first error says more about the reason.
            Err(_) if matches!(why, Why::Failed(_)) => Removed::Stays(why, own.into()),
            Err(error) => Removed::Stays(Why::Failed(error), own.into()),
        })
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

    /// Gives a file its name back, and never overwrites a file. The result is the name
    /// that it has now, or nothing if the system can do it only over another file.
    ///
    /// If somebody has taken the name, a file that `is_another` gets one with a number.
    /// The imported one does not, because the caller has to know the new name before.
    fn give_back(
        &self,
        own: &OsStr,
        name: &OsStr,
        is_another: bool,
        found: Option<&Stat>,
        at: At<'_>,
    ) -> io::Result<Option<OsString>> {
        let (mut tries, mut has_links) = (0, false);
        let numbers = |name| numbered(name).take(if is_another { usize::MAX } else { 0 });
        let mut names = numbers(name);
        let mut next = name.to_owned();
        loop {
            let moved = match has_links {
                false => self.rename_to(own, &next)?,
                true => self.link_to(own, &next, at)?,
            };
            match moved {
                Moved::Yes => return Ok(Some(next)),
                Moved::Taken => {}
                Moved::Impossible if has_links => return Ok(None),
                Moved::Impossible => {
                    // This way can leave two names after an interruption. The next
                    // start knows only the one that `own` has in it, and that one
                    // can be shorter.
                    let known = read(own).map_or(name, |(_, name)| name);
                    if !is_another && known != name {
                        return Ok(None);
                    }
                    has_links = true;
                    next = known.to_owned();
                    names = numbers(known);
                    continue;
                }
            }
            if found.is_some_and(|found| self.has_name_again(found, name)) {
                self.unlink(own)?;
                return Ok(Some(name.into()));
            }
            if tries < TRIES && self.is_free(&next) {
                tries += 1;
                sleep(PAUSE);
                continue;
            }
            match names.next() {
                Some(name) => next = name,
                None => return Ok(None),
            }
        }
    }

    fn rename_to(&self, own: &OsStr, name: &OsStr) -> io::Result<Moved> {
        match on_this_system(|| renameat_with(&self.0, own, &self.0, name, RenameFlags::NOREPLACE))
        {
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
        match on_this_system(|| linkat(&self.0, own, &self.0, name, AtFlags::empty())) {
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

/// Calls a function that not every file system has. No test can count on a mount of
/// such a system, so the tests have a switch for it.
fn on_this_system(call: impl FnOnce() -> rustix::io::Result<()>) -> rustix::io::Result<()> {
    #[cfg(test)]
    if tests::IS_SIMPLE.get() {
        return Err(Errno::NOSYS);
    }
    call()
}

#[derive(Debug, PartialEq, Eq)]
enum Moved {
    Yes,
    /// Something has the name.
    Taken,
    /// The file system can do it only over another file.
    Impossible,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs::{self, File};
    use std::io::Write;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use tempfile::TempDir;

    use super::*;
    use crate::checksum::StoredFile;

    /// A name, and what somebody does with the files.
    type Case = (&'static str, fn(&Test));

    thread_local! {
        /// Whether the file system has only the oldest functions.
        pub(super) static IS_SIMPLE: Cell<bool> = const { Cell::new(false) };
    }

    const NAME: &str = "scan.pdf";
    const IMPORTED: &str = "imported";
    const NEW: &str = "a new paper";
    const NEWER: &str = "one more paper";

    struct Test {
        place: TempDir,
        folder: SourceFolder,
        imported: Identity,
        checksum: String,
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
                checksum: checksum(IMPORTED),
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

        /// As a file system that gives a file another number with its new name, and
        /// perhaps another time.
        fn renumber(&self, name: impl AsRef<Path>, content: &str, has_new_time: bool) {
            let path = self.path(name);
            let time = fs::metadata(&path).unwrap().modified().unwrap();
            let minute = Duration::from_secs(if has_new_time { 60 } else { 0 });
            fs::write(self.path("scan.tmp"), content).unwrap();
            let new = File::options()
                .write(true)
                .open(self.path("scan.tmp"))
                .unwrap();
            new.set_modified(time + minute).unwrap();
            fs::rename(self.path("scan.tmp"), path).unwrap();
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

        /// What the archive knows about the imported file.
        fn known(&self) -> Imported<'_> {
            Imported {
                identity: &self.imported,
                checksum: &self.checksum,
            }
        }

        fn remove(&self, at: At<'_>) -> io::Result<Removed> {
            self.folder
                .remove_at(NAME.as_ref(), self.known(), &|| true, at)
        }

        fn take(&self) -> OsString {
            self.folder.take(NAME.as_ref(), &self.imported).unwrap()
        }

        /// The only file with a name of Depaper.
        fn own(&self) -> OsString {
            let (_, mut own) = self.all();
            assert_eq!(own.len(), 1);
            own.remove(0)
        }

        fn finish(&self) -> Removed {
            let own = self.own();
            let found = self.folder.unfinished(NAME.as_ref(), &self.imported);
            assert_eq!(found.unwrap().as_ref(), Some(&own));
            let finished = self
                .folder
                .finish(&own, NAME.as_ref(), self.known(), &|| true);
            finished.unwrap()
        }
    }

    fn checksum(content: &str) -> String {
        let Ok(StoredFile { sha256, .. }) = copy(&mut content.as_bytes(), &mut io::sink()) else {
            panic!("no file")
        };
        sha256
    }

    fn text(removed: io::Result<Removed>) -> String {
        format!("{:?}", removed.unwrap())
    }

    fn replaced(name: &str) -> String {
        format!("{:?}", Removed::Replaced(name.into()))
    }

    fn stays(why: Why, name: impl AsRef<OsStr>) -> String {
        format!("{:?}", Removed::Stays(why, name.as_ref().into()))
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
                let removed = test.remove(&mut |now| {
                    if now == moment {
                        write(&test);
                    }
                    Ok(())
                });
                let expected = match moment {
                    Moment::Seen => replaced(NAME),
                    _ => "Gone".into(),
                };
                assert_eq!(text(removed), expected, "{how} {moment:?}");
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
        assert_eq!(text(removed), replaced(NAME));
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
        assert_eq!(text(removed), replaced("scan-2.pdf"));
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
                    (false, false) => ("Gone".into(), vec![]),
                    (false, true) => ("Gone".into(), vec![(NAME, NEWER)]),
                    (true, false) => (replaced(NAME), vec![(NAME, NEW)]),
                    (true, true) => {
                        let both = vec![("scan-1.pdf", NEW), (NAME, NEWER)];
                        (replaced("scan-1.pdf"), both)
                    }
                };
                assert_eq!(text(Ok(test.finish())), removed, "{moment:?}");
                assert_eq!(test.visible(), named(&visible), "{moment:?}");
            }
        }
    }

    /// Without `RENAME_NOREPLACE`, a file has two names for a moment.
    #[test]
    fn a_file_with_two_names_loses_only_the_one_of_depaper() {
        for is_replaced in [false, true] {
            let test = Test::new(NAME);
            let own = test.take();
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
        assert_eq!(text(Ok(test.finish())), replaced(NAME));
        fs::remove_file(test.path("upload.pdf")).unwrap();
        assert_eq!(test.visible(), named(&[(NAME, NEW)]));
    }

    #[test]
    fn a_link_never_overwrites_a_file() {
        let test = Test::new(NAME);
        let own = test.take();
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
        let link = || Why::Failed(io::Error::other("it is a link"));
        assert_eq!(text(removed), stays(link(), NAME));
        assert!(fs::symlink_metadata(test.path(NAME)).unwrap().is_symlink());
        assert_eq!(text(test.remove(&mut |_| Ok(()))), "Missing");

        let test = Test::new(NAME);
        let removed = test.remove(&mut |now| {
            if now == Moment::Seen {
                fs::remove_file(test.path(NAME)).unwrap();
                fs::create_dir_all(test.path("scan.pdf/pages")).unwrap();
            }
            Ok(())
        });
        assert!(matches!(removed, Ok(Removed::Stays(Why::Failed(_), _))));
        assert!(test.path("scan.pdf/pages").is_dir());
    }

    /// The number and the time say nothing on some file systems.
    #[test]
    fn the_content_decides_about_another_number_or_time() {
        for has_new_time in [false, true] {
            for moment in [None, Some(Moment::Seen), Some(Moment::Renamed)] {
                for (content, is_imported) in [(IMPORTED, true), ("1mported", false)] {
                    let test = Test::new(NAME);
                    let change = |name: &OsStr| test.renumber(name, content, has_new_time);
                    if moment.is_none() {
                        change(NAME.as_ref());
                    }
                    let mut moments = Vec::new();
                    let removed = test.remove(&mut |now| {
                        moments.push(now);
                        match now {
                            Moment::Seen if moment == Some(now) => change(NAME.as_ref()),
                            Moment::Renamed if moment == Some(now) => change(&test.own()),
                            _ => {}
                        }
                        Ok(())
                    });
                    let case = format!("{has_new_time} {moment:?} {is_imported}");
                    let (expected, left) = match is_imported {
                        true => ("Gone".into(), vec![]),
                        false => (replaced(NAME), named(&[(NAME, content)])),
                    };
                    assert_eq!(text(removed), expected, "{case}");
                    assert_eq!(test.all(), (left, vec![]), "{case}");
                    // Another file does not lose its name for a moment without need.
                    let is_untouched = moment.is_none() && !is_imported;
                    let has_lost_it = moments.contains(&Moment::Renamed);
                    assert_eq!(has_lost_it, !is_untouched, "{case}");
                }
            }
        }
    }

    /// Without the help of the system, only the caller can say which name is free.
    #[test]
    fn a_file_that_stays_gets_no_name_that_nobody_knows() {
        let test = Test::new(NAME);
        let removed = test
            .folder
            .remove_at(NAME.as_ref(), test.known(), &|| false, &mut |now| {
                if now == Moment::Compared {
                    test.put(NAME, NEW);
                }
                Ok(())
            });
        let own = test.own();
        assert_eq!(text(removed), stays(Why::Needed, &own));
        let invented = invented_name(&own).unwrap();
        assert_eq!(test.folder.name_again(&own).unwrap(), invented);
        // Another server has done it already.
        assert!(test.folder.name_again(&own).is_err());
        let visible = invented.to_str().unwrap();
        assert!(visible.starts_with("scan-depaper-") && visible.ends_with(".pdf"));
        let all = named(&[(visible, IMPORTED), (NAME, NEW)]);
        assert_eq!(test.all(), (all, vec![]));

        // The name is always the same one, and it leads to the file after a stop.
        for _ in 0..3 {
            let size = test.imported.only_size();
            let own = test.folder.take(&invented, &size).unwrap();
            assert_eq!(invented_name(&own).as_ref(), Some(&invented));
            let found = test.folder.unfinished(&invented, &size).unwrap();
            assert_eq!(found.as_ref(), Some(&own));
            let known = Imported {
                identity: &size,
                ..test.known()
            };
            let finished = test.folder.finish(&own, &invented, known, &|| false);
            assert_eq!(text(finished), stays(Why::Needed, &invented));
        }
        fs::write(test.path(&own), NEWER).unwrap();
        assert!(test.folder.name_again(&own).is_err());
        assert_eq!(fs::read_to_string(test.path(&invented)).unwrap(), IMPORTED);
    }

    /// A mount of rclone has neither links nor a rename that keeps another file, and a
    /// file has another number after a rename.
    #[test]
    fn a_simple_file_system_loses_and_doubles_nothing() {
        IS_SIMPLE.set(true);
        for (content, may_go) in [(IMPORTED, true), (IMPORTED, false), ("1mported", true)] {
            let test = Test::new(NAME);
            let known = test.known();
            let removed = test
                .folder
                .remove_at(NAME.as_ref(), known, &|| may_go, &mut |now| {
                    match now {
                        Moment::Renamed => test.renumber(test.own(), content, false),
                        Moment::Compared => test.put(NAME, NEW),
                        _ => {}
                    }
                    Ok(())
                });
            let removed = removed.unwrap();
            let (mut all, own) = test.all();
            if content == IMPORTED && may_go {
                assert!(matches!(removed, Removed::Gone), "{removed:?}");
                assert_eq!((all, own), (named(&[(NAME, NEW)]), vec![]));
                continue;
            }
            // Only the imported file waits until somebody knows its new name.
            let name = match (removed, content == IMPORTED) {
                (Removed::Stays(Why::Needed, now), true) => {
                    assert_eq!(own, std::slice::from_ref(&now));
                    test.folder.name_again(&now).unwrap()
                }
                (Removed::Replaced(now), false) => now,
                (removed, _) => panic!("{removed:?}"),
            };
            let name = name.to_str().unwrap();
            assert!(name.starts_with("scan-depaper-"), "{name}");
            (all, _) = test.all();
            assert_eq!(all, named(&[(name, content), (NAME, NEW)]));
        }
    }

    #[test]
    fn a_file_with_one_name_is_not_opened() {
        let test = Test::new(NAME);
        let own = test.take();
        assert!(!test.folder.is_back(&own).unwrap());
        // Nobody can open a link here, so an answer shows that nobody has tried.
        fs::remove_file(test.path(&own)).unwrap();
        symlink("nothing", test.path(&own)).unwrap();
        assert!(!test.folder.is_back(&own).unwrap());
    }

    #[test]
    fn a_file_that_changes_while_depaper_reads_it_stays() {
        for is_hidden in [false, true] {
            let test = Test::new(NAME);
            let change = |name: &OsStr| test.renumber(name, IMPORTED, true);
            if !is_hidden {
                change(NAME.as_ref());
            }
            let removed = test.remove(&mut |now| {
                match now {
                    Moment::Renamed if is_hidden => change(&test.own()),
                    Moment::Read => {
                        let name = if is_hidden { test.own() } else { NAME.into() };
                        let path = test.path(name);
                        let mut file = File::options().append(true).open(path).unwrap();
                        file.write_all(b", page 2").unwrap();
                    }
                    _ => {}
                }
                Ok(())
            });
            assert_eq!(text(removed), stays(Why::Changes, NAME), "{is_hidden}");
            let content = format!("{IMPORTED}, page 2");
            assert_eq!(test.all(), (named(&[(NAME, &content)]), vec![]));
        }
    }

    #[test]
    fn nobody_reads_a_file_of_another_size() {
        let test = Test::new(NAME);
        test.put(NAME, "a longer content than the one of the import");
        // Only somebody who reads the file finds this out.
        let content = fs::read_to_string(test.path(NAME)).unwrap();
        let imported = Imported {
            identity: &test.imported,
            checksum: &checksum(&content),
        };
        let removed =
            test.folder
                .remove_at(NAME.as_ref(), imported, &|| true, &mut |_| Err(stop()));
        assert_eq!(text(removed), replaced(NAME));
        let own = test.take();
        let finished = test.folder.finish(&own, NAME.as_ref(), imported, &|| true);
        assert_eq!(text(finished), replaced(NAME));
    }

    #[test]
    fn a_file_without_an_import_gets_its_name_back() {
        let test = Test::new(NAME);
        let own = test.take();
        assert_eq!(test.folder.release(&own).unwrap(), NAME);
        let own = test.take();
        test.put(NAME, NEW);
        assert_eq!(test.folder.release(&own).unwrap(), "scan-1.pdf");
        let all = named(&[("scan-1.pdf", IMPORTED), (NAME, NEW)]);
        assert_eq!(test.all(), (all, vec![]));
        assert!(test.folder.release("letter.pdf".as_ref()).is_err());
    }

    #[test]
    fn only_the_file_of_this_import_is_unfinished() {
        let test = Test::new(NAME);
        let find = |name: &str, identity: &Identity| {
            let found = test.folder.unfinished(name.as_ref(), identity);
            found.unwrap()
        };
        assert_eq!(find(NAME, &test.imported), None);
        let own = test.take();
        test.put(NAME, NEW);
        let new = test.folder.identity(NAME.as_ref()).unwrap().unwrap();
        assert_eq!(find(NAME, &test.imported), Some(own.clone()));
        assert_eq!(find(NAME, &new), None);
        assert_eq!(find("letter.pdf", &test.imported), None);
        assert_eq!(find("scan-depaper-0f0f0f0f.pdf", &test.imported), None);
        let invented = invented_name(&own).unwrap().into_string().unwrap();
        assert_eq!(find(&invented, &new), Some(own));
    }

    /// The settings lead Depaper to its own files, and the file to delete is the
    /// one that the archive has.
    #[test]
    fn a_file_that_the_caller_misses_gets_its_name_back() {
        let test = Test::new(NAME);
        let has_copy = || test.path(NAME).exists();
        let removed = test.folder.remove(NAME.as_ref(), test.known(), &has_copy);
        assert_eq!(text(removed), stays(Why::Needed, NAME));
        assert_eq!(test.all(), (named(&[(NAME, IMPORTED)]), vec![]));

        let own = test.take();
        let finished = test
            .folder
            .finish(&own, NAME.as_ref(), test.known(), &has_copy);
        assert_eq!(text(finished), stays(Why::Needed, NAME));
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
            assert_eq!(text(removed), "Gone");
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
                let identity = test.folder.identity(name.as_ref()).unwrap().unwrap();
                let imported = Imported {
                    identity: &identity,
                    checksum: "",
                };
                test.folder.remove_at(name.as_ref(), imported, &|| true, at)
            };
            let removed = remove(&mut |now| {
                if now == Moment::Seen {
                    test.put(&name, NEW);
                }
                Ok(())
            });
            assert_eq!(text(removed), replaced(&name));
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
            let own = test.own();
            assert!(own.len() <= 255);
            let (old, _) = read(&own).unwrap();
            let found = test.folder.unfinished(name.as_ref(), &old).unwrap();
            assert_eq!(found.as_ref(), Some(&own));
            let invented = invented_name(&own).unwrap();
            for longest in LONGEST {
                let next = own_name(&invented, &old, longest);
                assert!(next.len() <= longest);
                assert!(longest < 255 || invented_name(&next).as_ref() == Some(&invented));
            }
            let back = test.folder.release(&own).unwrap();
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
