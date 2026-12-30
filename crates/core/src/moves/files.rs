//! What happens in the media folder when files get other names.
//!
//! These functions block, and they never ask the database.
//!
//! Two documents can have the same content, because somebody has stored one file
//! twice. So a file goes only if all of this is true:
//!
//! - The right file is at the name that the database has for this document, and
//!   somebody has just looked at it.
//! - The other name leads to the same file, to the very file of the note, or to
//!   a copy on another disk.
//! - Nobody else has the other name, in the database or in a note. The caller
//!   knows this.
//!
//! Otherwise it stays, and the log names it. A file too much is harmless.

use std::fs::{File, Metadata};

use depaper_storage::{
    Error, Extra as Same, Folder, Identity, MediaLock, MediaStore, NameRemoved, SecondName,
};

use super::notes::NotedMove;

/// How a file got its new name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// It had this name before.
    WasThere,
    /// It has both names.
    Linked,
    /// Another file has the new name, on another disk.
    Copied(Identity),
    /// It has only the new name. The note leads to it until the database does.
    Renamed,
}

/// The result for the files of one version. All of them have their new names, or
/// none.
#[derive(Debug)]
pub(super) enum Given {
    Names(Vec<Way>),
    /// A file cannot have two names, and paperless-ngx still needs the old one.
    Waits,
    Failed(Error),
    /// Some files have their new names and cannot go back. The note must stay.
    Stuck {
        reason: Error,
        stays: Error,
    },
}

/// Gives these files their new names. The old ones stay, except for files that
/// cannot have two. `needs_both` says that such a file must not move.
pub(super) fn give_names(lock: &MediaLock, files: &[NotedMove], needs_both: bool) -> Given {
    let mut ways: Vec<Option<Way>> = Vec::new();
    let mut problem = None;
    // A file whose error came from the disk can have its new name all the same,
    // for example if a network share went away just after the change.
    let mut in_doubt = None;
    for file in files {
        if file.was_there {
            ways.push(Some(Way::WasThere));
            continue;
        }
        let folder = file.part.folder();
        match lock.add_name(folder, &file.from, &file.to, !needs_both) {
            Ok(SecondName::Linked) => ways.push(Some(Way::Linked)),
            Ok(SecondName::Copied(_, identity)) => ways.push(Some(Way::Copied(identity))),
            Ok(SecondName::Refused) if needs_both => {
                problem = Some(None);
                break;
            }
            // These come last, so that a problem with another file finds
            // everything at its old place.
            Ok(SecondName::Refused) => ways.push(None),
            Err(error) => {
                in_doubt = error.of_the_disk().map(|_| file);
                problem = Some(Some(error));
                break;
            }
        }
    }
    if problem.is_none() {
        for (way, file) in ways.iter_mut().zip(files) {
            if way.is_some() {
                continue;
            }
            match lock.move_file(file.part.folder(), &file.from, &file.to) {
                Ok(()) => *way = Some(Way::Renamed),
                Err(error) => {
                    in_doubt = error.of_the_disk().map(|_| file);
                    problem = Some(Some(error));
                    break;
                }
            }
        }
    }
    let Some(problem) = problem else {
        return Given::Names(ways.into_iter().flatten().collect());
    };
    let given = files.iter().zip(ways).filter_map(|(file, way)| match way {
        None | Some(Way::WasThere) => None,
        Some(Way::Copied(copy)) => Some((file, Some(copy))),
        Some(Way::Linked | Way::Renamed) => Some((file, None)),
    });
    let mut stays = None;
    for (file, copy) in given.chain(in_doubt.map(|file| (file, None))) {
        if let Err(error) = take_back(lock, file, copy.as_ref()) {
            stays.get_or_insert(error);
        }
    }
    match (problem, stays) {
        (None, None) => Given::Waits,
        (Some(error), None) => Given::Failed(error),
        (reason, Some(stays)) => Given::Stuck {
            reason: reason.unwrap_or_else(|| Error::Missing {
                path: lock.media().folder(Folder::Originals),
            }),
            stays,
        },
    }
}

/// Whether a file is the one of the note. A new name on the same disk changes
/// neither its number nor its time, and a copy has the same content.
fn is_noted(
    media: &MediaStore,
    file: &NotedMove,
    path: &str,
    found: &Identity,
) -> Result<bool, Error> {
    if found.as_str() == file.identity {
        return Ok(true);
    }
    let folder = file.part.folder();
    Ok(match &file.checksum {
        Some(checksum) => media.checksum(folder, path)?.sha256 == *checksum,
        None => false,
    })
}

/// What is at one of the two places of a file.
enum Place {
    Nothing,
    Right(Identity),
    Other(Identity),
}

/// `known` is what the database says about the file. After a copy to another
/// disk, that is the new one.
fn place(
    media: &MediaStore,
    file: &NotedMove,
    known: Option<&str>,
    path: &str,
) -> Result<Place, Error> {
    let Some(found) = identity(media, file.part.folder(), path)? else {
        return Ok(Place::Nothing);
    };
    let is_right = known == Some(found.as_str()) || is_noted(media, file, path, &found)?;
    Ok(match is_right {
        true => Place::Right(found),
        false => Place::Other(found),
    })
}

/// Whether the file of a note is at this place.
pub(super) fn is_at(
    media: &MediaStore,
    file: &NotedMove,
    known: Option<&str>,
    path: &str,
) -> Result<bool, Error> {
    let found = place(media, file, known, path)?;
    Ok(matches!(found, Place::Right(_)))
}

/// The identity of a hard link left by competing moves. Check again before
/// cleanup. If only that link remains, the usual recovery can give it back
/// its name, provided that it is still the file we saw.
pub(super) fn link(
    lock: &MediaLock,
    file: &NotedMove,
    known: Option<&str>,
    kept: &str,
    extra: &str,
    previous: Option<&str>,
) -> Result<Option<String>, Error> {
    let (media, folder) = (lock.media(), file.part.folder());
    let other = identity(media, folder, extra)?;
    match place(media, file, known, kept)? {
        Place::Right(found) => {
            if other.is_none() || !lock.has_second_name(folder, kept, extra, &found)? {
                return Ok(None);
            }
            if previous.is_some_and(|link| link != found.as_str()) {
                return Err(media.changed(folder, extra));
            }
            Ok(Some(found.as_str().into()))
        }
        Place::Nothing
            if previous.is_some() && previous == other.as_ref().map(Identity::as_str) =>
        {
            Ok(previous.map(Into::into))
        }
        _ if previous.is_some() => Err(media.changed(folder, kept)),
        _ => Ok(None),
    }
}

/// Opens a file that has only its new name. It is not there if its move is over
/// in the meantime, or if another file has this name.
///
/// `can_be_changed` says that a user can change a file by hand here. Then every
/// file with this name is the right one: nobody else gets the name while the
/// note has it. So the caller asks for the note again afterward.
pub(crate) fn open_moved(
    media: &MediaStore,
    noted: &NotedMove,
    can_be_changed: bool,
) -> Result<Option<(String, File, Metadata)>, Error> {
    let (folder, path) = (noted.part.folder(), &noted.to);
    let file = media.open_file(folder, path)?;
    let metadata = file.metadata().map_err(|source| Error::Io {
        path: media.folder(folder).join(path),
        source,
    })?;
    let is_right = can_be_changed || is_noted(media, noted, path, &Identity::of(&metadata))?;
    Ok(is_right.then(|| (path.clone(), file, metadata)))
}

/// What is at a place now.
pub(super) fn identity(
    media: &MediaStore,
    folder: Folder,
    path: &str,
) -> Result<Option<Identity>, Error> {
    let file = match media.open_file(folder, path) {
        Err(Error::Missing { .. }) => return Ok(None),
        file => file?,
    };
    let metadata = file.metadata().map_err(|source| Error::Io {
        path: media.folder(folder).join(path),
        source,
    })?;
    Ok(Some(Identity::of(&metadata)))
}

/// What may happen to the name that the database does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Extra<'a> {
    /// Nobody else has it. The identity is the one of the file that this
    /// document had there, if it is known.
    Goes(Option<&'a Identity>),
    /// Nobody removes it. But it can become the name that the database has, if
    /// that one is missing.
    Leave,
    /// paperless-ngx needs it. The file can have both.
    Needed,
    /// Perhaps it belongs to somebody else, and the file there too. Nothing
    /// happens to it.
    InDoubt,
}

/// What [`settle`] has found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Settled {
    /// The file is at its place, and the other name does not matter anymore.
    Done,
    /// The file is at its place, and another one has the other name.
    OtherFile,
    /// The same, and the other one has the same size. Perhaps it is a copy that
    /// an interrupted move, or a backup that does not know files with two names,
    /// has left.
    PerhapsCopy,
    /// The file is at its place, and somebody needs the other name.
    Both,
    /// The file has only the other name, and somebody needs this one.
    OnlyExtra,
    /// The file is at neither place. Perhaps the folder is not mounted, or its
    /// backup is not complete yet.
    Missing,
    /// Another file is at its place.
    Taken,
}

/// Brings a file to the name that the database has, and takes the other one
/// away. It can run again, however far it was.
///
/// Only the first three answers say that the right file is at its place. For the
/// others, the note is all that leads to it, and must stay.
pub(super) fn settle(
    lock: &MediaLock,
    file: &NotedMove,
    known: Option<&str>,
    (kept, extra): (&str, &str),
    what: Extra<'_>,
) -> Result<Settled, Error> {
    let (media, folder) = (lock.media(), file.part.folder());
    let at_extra = || identity(media, folder, extra);
    let found = match place(media, file, known, kept)? {
        Place::Right(found) => found,
        Place::Nothing => {
            if !is_at(media, file, known, extra)? {
                return Ok(Settled::Missing);
            }
            return Ok(match what {
                Extra::InDoubt => Settled::OnlyExtra,
                Extra::Needed => match lock.add_name(folder, extra, kept, false)? {
                    SecondName::Refused => Settled::OnlyExtra,
                    SecondName::Linked | SecondName::Copied(..) => Settled::Both,
                },
                Extra::Goes(_) | Extra::Leave => {
                    lock.move_file(folder, extra, kept)?;
                    Settled::Done
                }
            });
        }
        // Somebody has changed the file under both names. Or nobody has ever
        // read it, and there is no other one.
        Place::Other(found) => match at_extra()? {
            Some(same) if same == found => found,
            None if file.checksum.is_none() => found,
            _ => return Ok(Settled::Taken),
        },
    };
    let own = match what {
        Extra::Leave => return Ok(Settled::Done),
        Extra::Needed | Extra::InDoubt => {
            return Ok(match at_extra()? {
                Some(_) => Settled::Both,
                None => Settled::Done,
            });
        }
        Extra::Goes(own) => own,
    };
    let recognized = own.map(Same::Known).into_iter().chain([Same::Copy]);
    for recognized in recognized {
        match lock.remove_name(folder, (extra, recognized), (kept, &found))? {
            NameRemoved::OtherFile => {}
            NameRemoved::Yes | NameRemoved::WasMissing | NameRemoved::SameName => {
                return Ok(Settled::Done);
            }
        }
    }
    Ok(match at_extra()? {
        Some(other) if other.has_size_of(&found) => Settled::PerhapsCopy,
        Some(_) => Settled::OtherFile,
        None => Settled::Done,
    })
}

/// Brings a file back to its old name, just after this process has given it the
/// new one. An error means that it perhaps has only this one.
fn take_back(lock: &MediaLock, file: &NotedMove, copy: Option<&Identity>) -> Result<(), Error> {
    let names = (&*file.from, &*file.to);
    let path = || lock.media().folder(file.part.folder()).join(&file.from);
    match settle(lock, file, None, names, Extra::Goes(copy))? {
        Settled::Done | Settled::OtherFile | Settled::PerhapsCopy | Settled::Both => Ok(()),
        Settled::Taken => Err(Error::AlreadyExists { path: path() }),
        Settled::Missing | Settled::OnlyExtra => Err(Error::Missing { path: path() }),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use depaper_storage::MediaStore;

    use super::super::notes::Part;
    use super::*;

    struct World {
        _folder: tempfile::TempDir,
        media: MediaStore,
    }

    impl World {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let media = MediaStore::open(folder.path()).unwrap();
            Self {
                _folder: folder,
                media,
            }
        }

        fn put(&self, part: Part, path: &str, content: &str) {
            let path = self.media.folder(part.folder()).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        fn file(&self, part: Part, from: &str, to: &str) -> NotedMove {
            let (identity, checksum) = self.media.read_identity(part.folder(), from).unwrap();
            NotedMove {
                version: 12,
                part,
                from: from.into(),
                to: to.into(),
                identity: identity.as_str().into(),
                checksum: Some(checksum),
                was_there: false,
            }
        }

        fn lock(&self) -> MediaLock {
            self.media.lock(Duration::from_secs(10)).unwrap()
        }

        fn there(&self, part: Part) -> Vec<String> {
            let folder = self.media.folder(part.folder());
            let mut names = Vec::new();
            let mut open = vec![folder.clone()];
            while let Some(next) = open.pop() {
                for entry in fs::read_dir(next).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        open.push(path.clone());
                    }
                    let name = path.strip_prefix(&folder).unwrap();
                    names.push(name.to_str().unwrap().to_owned());
                }
            }
            names.sort();
            names
        }
    }

    #[test]
    fn both_files_get_their_names_or_neither() {
        let world = World::new();
        world.put(Part::Original, "a.png", "original");
        world.put(Part::Archive, "a.pdf", "archive");
        let mut files = vec![
            world.file(Part::Original, "a.png", "2024/b.png"),
            world.file(Part::Archive, "a.pdf", "2024/b.pdf"),
        ];
        world.put(Part::Archive, "2024/b.pdf", "of somebody else");
        let lock = world.lock();
        let failed = give_names(&lock, &files, false);
        assert!(
            matches!(failed, Given::Failed(Error::AlreadyExists { .. })),
            "{failed:?}"
        );
        assert_eq!(world.there(Part::Original), ["a.png"]);
        assert_eq!(world.there(Part::Archive), ["2024", "2024/b.pdf", "a.pdf"]);

        files[1].to = "2024/b_01.pdf".into();
        let given = give_names(&lock, &files, false);
        let Given::Names(ways) = given else {
            panic!("{given:?}")
        };
        assert_eq!(ways, [Way::Linked, Way::Linked]);
        for file in &files {
            let names = (&*file.to, &*file.from);
            let settled = settle(&lock, file, None, names, Extra::Goes(None));
            assert_eq!(settled.unwrap(), Settled::Done);
        }
        assert_eq!(world.there(Part::Original), ["2024", "2024/b.png"]);
        assert_eq!(
            world.there(Part::Archive),
            ["2024", "2024/b.pdf", "2024/b_01.pdf"]
        );
    }

    #[test]
    fn a_file_comes_back_from_every_step() {
        // The links are there, the file has only its new name, and nothing has
        // happened yet.
        for step in 0..3 {
            let world = World::new();
            world.put(Part::Original, "a.png", "original");
            let file = world.file(Part::Original, "a.png", "2024/b.png");
            let lock = world.lock();
            let folder = Folder::Originals;
            match step {
                0 => drop(lock.add_name(folder, "a.png", "2024/b.png", true).unwrap()),
                1 => lock.move_file(folder, "a.png", "2024/b.png").unwrap(),
                _ => {}
            }
            for _ in 0..2 {
                take_back(&lock, &file, None).unwrap();
                assert_eq!(world.there(Part::Original), ["a.png"], "{step}");
            }
        }
    }

    #[test]
    fn the_file_of_somebody_else_is_not_taken_back() {
        let world = World::new();
        world.put(Part::Original, "a.png", "original");
        let file = world.file(Part::Original, "a.png", "b.png");
        world.put(Part::Original, "b.png", "of somebody else");
        let lock = world.lock();
        take_back(&lock, &file, None).unwrap();
        assert_eq!(world.there(Part::Original), ["a.png", "b.png"]);
        fs::remove_file(world.media.folder(Folder::Originals).join("a.png")).unwrap();
        let missing = take_back(&lock, &file, None);
        assert!(matches!(missing, Err(Error::Missing { .. })), "{missing:?}");
        assert_eq!(world.there(Part::Original), ["b.png"]);
    }

    /// What is at the place of the database and at the other one, and what
    /// happens then. Nothing here takes the last copy away. Two files with the
    /// same content can belong to two documents, so both stay.
    #[test]
    fn a_file_is_settled_only_at_its_place() {
        const RIGHT: Option<&str> = Some("original");
        const OTHER: Option<&str> = Some("changed!");
        const SHORT: Option<&str> = Some("short");
        const GONE: Option<&str> = None;
        const LINK: Option<&str> = Some("a second name of the other file");
        const GOES: Extra = Extra::Goes(None);
        let cases = [
            ((RIGHT, LINK), GOES, Settled::Done, (RIGHT, GONE)),
            ((RIGHT, LINK), Extra::Leave, Settled::Done, (RIGHT, RIGHT)),
            ((RIGHT, LINK), Extra::Needed, Settled::Both, (RIGHT, RIGHT)),
            ((RIGHT, RIGHT), GOES, Settled::PerhapsCopy, (RIGHT, RIGHT)),
            ((RIGHT, RIGHT), Extra::Leave, Settled::Done, (RIGHT, RIGHT)),
            ((RIGHT, RIGHT), Extra::Needed, Settled::Both, (RIGHT, RIGHT)),
            ((RIGHT, GONE), GOES, Settled::Done, (RIGHT, GONE)),
            ((RIGHT, GONE), Extra::Needed, Settled::Done, (RIGHT, GONE)),
            // Nobody reads it, so the same size is enough for a doubt.
            ((RIGHT, OTHER), GOES, Settled::PerhapsCopy, (RIGHT, OTHER)),
            ((RIGHT, SHORT), GOES, Settled::OtherFile, (RIGHT, SHORT)),
            ((GONE, RIGHT), GOES, Settled::Done, (RIGHT, GONE)),
            ((GONE, RIGHT), Extra::Leave, Settled::Done, (RIGHT, GONE)),
            ((GONE, RIGHT), Extra::Needed, Settled::Both, (RIGHT, RIGHT)),
            (
                (GONE, RIGHT),
                Extra::InDoubt,
                Settled::OnlyExtra,
                (GONE, RIGHT),
            ),
            ((RIGHT, LINK), Extra::InDoubt, Settled::Both, (RIGHT, RIGHT)),
            ((RIGHT, GONE), Extra::InDoubt, Settled::Done, (RIGHT, GONE)),
            ((GONE, GONE), GOES, Settled::Missing, (GONE, GONE)),
            ((GONE, GONE), Extra::Needed, Settled::Missing, (GONE, GONE)),
            ((GONE, OTHER), GOES, Settled::Missing, (GONE, OTHER)),
            ((OTHER, RIGHT), GOES, Settled::Taken, (OTHER, RIGHT)),
            ((OTHER, GONE), GOES, Settled::Taken, (OTHER, GONE)),
        ];
        for ((kept, extra), what, expected, after) in cases {
            let world = World::new();
            world.put(Part::Original, "first", "original");
            let file = world.file(Part::Original, "first", "extra");
            let path = |name: &str| world.media.folder(Folder::Originals).join(name);
            fs::remove_file(path("first")).unwrap();
            for (name, content) in [("kept", kept), ("extra", extra)] {
                match content {
                    LINK => fs::hard_link(path("kept"), path(name)).unwrap(),
                    Some(content) => world.put(Part::Original, name, content),
                    None => {}
                }
            }
            let lock = world.lock();
            for _ in 0..2 {
                let settled = settle(&lock, &file, None, ("kept", "extra"), what);
                assert_eq!(settled.unwrap(), expected, "{kept:?} {extra:?} {what:?}");
                let now = ["kept", "extra"].map(|name| fs::read_to_string(path(name)).ok());
                assert_eq!(
                    (now[0].as_deref(), now[1].as_deref()),
                    after,
                    "{kept:?} {extra:?} {what:?}"
                );
            }
        }
    }

    /// Some systems copy a file to another part of what looks like one disk.
    /// Then only the note can say that the old file is the one of this document.
    #[test]
    fn a_copied_file_goes_only_if_the_note_knows_it() {
        for is_known in [true, false] {
            let world = World::new();
            world.put(Part::Original, "a.png", "original");
            let file = world.file(Part::Original, "a.png", "b.png");
            world.put(Part::Original, "b.png", "original");
            let known = match is_known {
                true => file.identity.clone(),
                false => "of somebody else".into(),
            };
            let what = Extra::Goes(Some(&Identity::from_text(&known)));
            let settled = settle(&world.lock(), &file, None, ("b.png", "a.png"), what);
            let (expected, there) = match is_known {
                true => (Settled::Done, vec!["b.png"]),
                false => (Settled::PerhapsCopy, vec!["a.png", "b.png"]),
            };
            assert_eq!(settled.unwrap(), expected);
            assert_eq!(world.there(Part::Original), there);
        }
    }

    /// The archive file of an old installation can be without a checksum. If the
    /// whole folder has moved to another disk, nobody can recognize it.
    #[test]
    fn a_file_without_a_checksum_needs_only_one_name() {
        let world = World::new();
        world.put(Part::Archive, "a.pdf", "archive");
        let mut file = world.file(Part::Archive, "a.pdf", "b.pdf");
        (file.checksum, file.identity) = (None, "of the last disk".into());
        let lock = world.lock();
        let settle = |kept, extra| settle(&lock, &file, None, (kept, extra), Extra::Goes(None));
        assert_eq!(settle("a.pdf", "b.pdf").unwrap(), Settled::Done);
        assert_eq!(settle("b.pdf", "a.pdf").unwrap(), Settled::Missing);
        // Both can be right.
        world.put(Part::Archive, "b.pdf", "archive");
        assert_eq!(settle("a.pdf", "b.pdf").unwrap(), Settled::Taken);
        assert_eq!(world.there(Part::Archive), ["a.pdf", "b.pdf"]);
    }

    /// An editor that writes into the file changes it under both names.
    #[test]
    fn a_file_that_changed_under_both_names_loses_one() {
        let world = World::new();
        world.put(Part::Original, "a.png", "original");
        let file = world.file(Part::Original, "a.png", "b.png");
        let lock = world.lock();
        lock.add_name(Folder::Originals, "a.png", "b.png", false)
            .unwrap();
        world.put(Part::Original, "b.png", "changed by hand");
        take_back(&lock, &file, None).unwrap();
        assert_eq!(world.there(Part::Original), ["a.png"]);
    }
}
