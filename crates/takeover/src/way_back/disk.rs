//! Whether the files in the media folder are the ones that Depaper means.

use std::time::{Duration, Instant};

use depaper_storage::{Error as StorageError, Identity, MediaStore};

use super::hints::Hints;
use super::versions::{Part, Stored};

/// A version whose files somebody has to look at.
pub struct Check {
    pub stored: Stored,
    pub hints: Hints,
    /// The hints that lead to the file of another document.
    pub held: Hints,
    /// Nothing for a file that the version does not have.
    pub results: [Option<Found>; 3],
}

/// What is known about one file after the look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The file is there. The values are what has changed.
    There {
        moved_to: Option<String>,
        identity: Option<Identity>,
        checksum: Option<String>,
        /// Only the content says that it is the right one. Another document can
        /// have the same content.
        is_copy: bool,
        /// The old database names the same file, and Depaper has given it
        /// another name. paperless-ngx has changed its own name since then.
        old_name: Option<String>,
    },
    Lost {
        /// There is something at a place where the file can be.
        has_other: bool,
    },
}

/// What a file is, and what it contains.
pub enum Content {
    Read(Identity, String),
    Missing,
    /// Something is there that cannot be the file.
    Other,
}

impl Content {
    pub fn read(media: &MediaStore, stored: &Stored, part: Part, path: &str) -> Self {
        match media.read_identity(stored.version.folder(part), path) {
            // A thumbnail without content is the rest of a failure.
            Ok((identity, _)) if part == Part::Thumbnail && identity.is_empty() => Self::Other,
            Ok((identity, checksum)) => Self::Read(identity, checksum),
            Err(StorageError::Missing { .. }) => Self::Missing,
            Err(
                StorageError::OtherUnicodeForm { .. }
                | StorageError::NotAFolder { .. }
                | StorageError::NotAFile { .. }
                | StorageError::NameRefused { .. }
                | StorageError::NameTooLong { .. },
            ) => Self::Other,
            Err(error) => {
                tracing::error!("Depaper does not use a file that it cannot check: {error}");
                Self::Other
            }
        }
    }
}

impl Check {
    pub fn new(stored: Stored, hints: Hints) -> Self {
        Self {
            stored,
            hints,
            held: Hints::default(),
            results: [const { None }; 3],
        }
    }

    pub fn look(&mut self, media: &MediaStore, progress: &mut Progress) {
        for part in Part::ALL {
            if self.stored.version.paths[part as usize].is_some() {
                self.results[part as usize] = Some(self.find(media, part));
                progress.count();
            }
        }
    }

    /// Looks again for the files whose result does not count anymore.
    pub fn look_again(&mut self, media: &MediaStore, _: &mut Progress) {
        for part in Part::WITH_PATH {
            let slot = part as usize;
            if self.results[slot].is_none() && self.stored.version.paths[slot].is_some() {
                self.results[slot] = Some(self.find(media, part));
            }
        }
    }

    /// Whether the media folder is there. A wrong file at the place of an
    /// original shows it too.
    pub fn has_original(&self) -> bool {
        !matches!(
            self.results[Part::Original as usize],
            Some(Found::Lost { has_other: false })
        )
    }

    /// Looks for one file. Only what Depaper has noted about it counts: the
    /// number, the size and the time that the file system gave, or the
    /// checksum.
    fn find(&self, media: &MediaStore, part: Part) -> Found {
        let slot = part as usize;
        let own = self.stored.version.paths[slot].as_ref();
        let hint = self.hints.get(slot).into_iter().flatten().next();
        // Depaper has left this name to paperless-ngx, and uses another one.
        let is_left = hint.is_some_and(|hint| {
            let mut left = self.stored.old_names.iter();
            left.any(|name| name.part == part.name() && name.path == *hint)
        });
        // The path of Depaper can belong to another document with the same
        // content, so the one of the old database comes first.
        let places = match is_left {
            true => [own, hint],
            false => [hint, own],
        };
        let places = || {
            let places = places.into_iter().flatten();
            places.map(|path| (path, Some(path) != own))
        };
        let known = self.stored.identities[slot].as_ref();
        let checksum = self.stored.checksums[slot].as_ref();
        if known.is_some() && checksum.is_some() {
            // This opens no file. A large archive can be on a slow network
            // disk.
            let folder = self.stored.version.folder(part);
            let is_known = |path: &String| media.identity(folder, path).as_ref() == known;
            let own = own.filter(|path| is_known(path));
            let hint = hint.filter(|path| is_known(path));
            if own.is_some() || hint.is_some() {
                // With both names, it is one file, and Depaper keeps its own.
                let hint = hint.cloned();
                let (moved_to, old_name) = match own {
                    Some(_) => (None, hint.filter(|_| !is_left)),
                    None => (hint, None),
                };
                return Found::There {
                    moved_to,
                    identity: None,
                    checksum: None,
                    is_copy: false,
                    old_name,
                };
            }
        }
        let mut has_other = false;
        for (path, is_new) in places() {
            let (identity, content) = match Content::read(media, &self.stored, part, path) {
                Content::Read(identity, content) => (identity, content),
                Content::Missing => continue,
                Content::Other => {
                    has_other = true;
                    continue;
                }
            };
            let is_right = match checksum {
                Some(checksum) => *checksum == content,
                None => known == Some(&identity),
            };
            if is_right {
                return Found::There {
                    moved_to: is_new.then(|| path.clone()),
                    is_copy: known != Some(&identity),
                    identity: Some(identity),
                    checksum: checksum.is_none().then_some(content),
                    old_name: None,
                };
            }
            has_other = true;
        }
        // Depaper was stopped while the file had only its new name. The server
        // gives the old one back when it has started.
        let is_mine = |path: &str| match media.read_identity(self.stored.version.folder(part), path)
        {
            Ok((identity, content)) => {
                known == Some(&identity) || checksum.is_some_and(|checksum| *checksum == content)
            }
            Err(_) => false,
        };
        let mut on_the_way = self.stored.on_the_way.iter();
        let is_on_the_way = on_the_way
            .any(|file| file.part == part.name() && Some(&file.from) == own && is_mine(&file.to));
        if is_on_the_way {
            return Found::There {
                moved_to: None,
                identity: None,
                checksum: None,
                is_copy: false,
                old_name: None,
            };
        }
        Found::Lost { has_other }
    }
}

/// Says in the log how far a long look at the files is.
#[derive(Clone)]
pub struct Progress {
    total: usize,
    done: usize,
    last_message: Instant,
}

impl Progress {
    const PAUSE: Duration = Duration::from_secs(10);

    pub fn new(total: usize) -> Self {
        Self {
            total,
            done: 0,
            last_message: Instant::now(),
        }
    }

    pub fn count(&mut self) {
        self.done += 1;
        if self.last_message.elapsed() >= Self::PAUSE {
            self.last_message = Instant::now();
            tracing::info!(
                "Depaper has looked at {} of {} files",
                self.done,
                self.total.max(self.done)
            );
        }
    }
}
