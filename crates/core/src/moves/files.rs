//! What happens in the media folder when files get other names.
//!
//! These functions block, and they never ask the database.

use std::fs::{File, Metadata};

use depaper_storage::{
    Error, Extra, Folder, Identity, MediaLock, MediaStore, NameRemoved, SecondName,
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
                    problem = Some(Some(error));
                    break;
                }
            }
        }
    }
    let Some(problem) = problem else {
        return Given::Names(ways.into_iter().flatten().collect());
    };
    let mut stays = None;
    for (file, way) in files.iter().zip(ways) {
        if matches!(way, None | Some(Way::WasThere)) {
            continue;
        }
        if let Err(error) = take_back(lock, file) {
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

/// Opens a file that has only its new name. It is not there if its move is over
/// in the meantime, or if another file has this name.
pub(crate) fn open_moved(
    media: &MediaStore,
    noted: &NotedMove,
) -> Result<Option<(String, File, Metadata)>, Error> {
    let (folder, path) = (noted.part.folder(), &noted.to);
    let file = media.open_file(folder, path)?;
    let metadata = file.metadata().map_err(|source| Error::Io {
        path: media.folder(folder).join(path),
        source,
    })?;
    let is_right = is_noted(media, noted, path, &Identity::of(&metadata))?;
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

/// Brings a file back to its old name, however far its move was. It can run
/// again. An error means that the file perhaps has only its new name.
pub(super) fn take_back(lock: &MediaLock, file: &NotedMove) -> Result<(), Error> {
    if file.was_there {
        return Ok(());
    }
    let (media, folder) = (lock.media(), file.part.folder());
    if let Some(found) = identity(media, folder, &file.from)? {
        // The old name was never away. The file there can be a new one by now,
        // and then the other one stays too.
        lock.remove_name(folder, (&file.to, Extra::Copy), (&file.from, &found))?;
        return Ok(());
    }
    match identity(media, folder, &file.to)? {
        Some(found) if is_noted(media, file, &file.to, &found)? => {
            lock.move_file(folder, &file.to, &file.from)
        }
        // Somebody has taken the file away.
        _ => Ok(()),
    }
}

/// What happened to an old name.
#[derive(Debug)]
pub(super) enum OldPlace {
    Gone,
    /// Another file is there now, or the kept file is not the same. The old name
    /// stays, and nobody looks at it again.
    Stays,
    /// The kept file is not there. Perhaps the whole folder is missing.
    NothingKept,
}

/// Takes the old name away. The file goes only if the same content is at the
/// place that the database has, so this never deletes the last copy.
pub(super) fn remove_old_name(
    lock: &MediaLock,
    folder: Folder,
    old: &str,
    kept: &str,
) -> Result<OldPlace, Error> {
    let Some(found) = identity(lock.media(), folder, kept)? else {
        return Ok(OldPlace::NothingKept);
    };
    let removed = lock.remove_name(folder, (old, Extra::Copy), (kept, &found))?;
    Ok(match removed {
        NameRemoved::OtherFile => OldPlace::Stays,
        NameRemoved::Yes | NameRemoved::WasMissing | NameRemoved::SameName => OldPlace::Gone,
    })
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
            let folder = file.part.folder();
            let removed = remove_old_name(&lock, folder, &file.from, &file.to);
            assert!(matches!(removed, Ok(OldPlace::Gone)), "{removed:?}");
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
                take_back(&lock, &file).unwrap();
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
        take_back(&lock, &file).unwrap();
        assert_eq!(world.there(Part::Original), ["a.png", "b.png"]);
        fs::remove_file(world.media.folder(Folder::Originals).join("a.png")).unwrap();
        take_back(&lock, &file).unwrap();
        assert_eq!(world.there(Part::Original), ["b.png"]);
    }

    #[test]
    fn the_last_copy_never_goes() {
        let world = World::new();
        world.put(Part::Original, "a.png", "original");
        let lock = world.lock();
        let remove = |kept: &str| remove_old_name(&lock, Folder::Originals, "a.png", kept);
        assert!(matches!(remove("b.png"), Ok(OldPlace::NothingKept)));
        world.put(Part::Original, "b.png", "changed!");
        assert!(matches!(remove("b.png"), Ok(OldPlace::Stays)));
        assert_eq!(world.there(Part::Original), ["a.png", "b.png"]);
    }
}
