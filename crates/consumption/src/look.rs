//! One look at everything in the folder.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use depaper_storage::{Entry, Identity, SourceFolder};

use crate::choice::{Choice, Verdict};

/// What is in the folder at one moment. All names are below the root.
#[derive(Debug, Default)]
pub(crate) struct Look {
    pub files: HashMap<PathBuf, Seen>,
    /// The root has an empty name.
    pub folders: HashMap<PathBuf, SeenFolder>,
    pub strange: Vec<(PathBuf, Strange)>,
    /// The known files that need too many steps, and that are still there.
    pub unclear: HashSet<PathBuf>,
}

/// A file that nobody has to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub identity: Identity,
    /// The device of its folder.
    pub device: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SeenFolder {
    pub device: u64,
    /// As the place of a disk or a share that is away.
    pub is_empty: bool,
    pub is_complete: bool,
}

/// Something that looks like a document, and that Depaper leaves alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Strange {
    Link,
    /// A pipe, a socket or a device.
    NoFile,
    /// The pattern that needs too many steps.
    Unclear(String),
    Unreadable(String),
    /// The archive refuses this one, and perhaps no other.
    Refused(String),
}

/// What is at a name now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Now {
    There(Seen),
    /// Nothing is there. The device is the one of the next folder above.
    Gone(u64),
}

impl Look {
    /// `enter` is called for each folder before its content is read. A file that
    /// comes later is noticed in another way then. `known` are files that need
    /// too many steps, so nobody has to try it again.
    pub fn new(
        root: &Path,
        choice: &Choice,
        known: &HashSet<PathBuf>,
        mut enter: impl FnMut(&Path),
    ) -> io::Result<Self> {
        let mut look = Self::default();
        let mut open = vec![PathBuf::new()];
        while let Some(name) = open.pop() {
            enter(&name);
            let read = look.read(root, &name, choice, known, &mut open);
            let Err(error) = read else { continue };
            if name.as_os_str().is_empty() {
                return Err(error);
            }
            // Somebody has taken the folder away.
            if error.kind() != ErrorKind::NotFound {
                // So nobody takes its files for gone.
                look.folders.entry(name.clone()).or_default().is_complete = false;
                look.strange
                    .push((name, Strange::Unreadable(error.to_string())));
            }
        }
        Ok(look)
    }

    fn read(
        &mut self,
        root: &Path,
        name: &Path,
        choice: &Choice,
        known: &HashSet<PathBuf>,
        open: &mut Vec<PathBuf>,
    ) -> io::Result<()> {
        let folder = SourceFolder::open(root, name)?;
        let mut seen = SeenFolder {
            device: folder.device()?,
            is_empty: true,
            is_complete: false,
        };
        self.folders.insert(name.into(), seen);
        let mut files = Vec::new();
        folder.each(|entry, kind| {
            seen.is_empty = false;
            let path = name.join(&entry);
            if kind == Entry::Folder {
                if choice.takes_folder(&entry) {
                    open.push(path);
                }
                return;
            }
            if known.contains(&path) {
                self.unclear.insert(path);
                return;
            }
            match (choice.of_file(&entry), kind) {
                (Verdict::Document, Entry::File) => files.push((entry, path)),
                (Verdict::Unclear(pattern), Entry::File) => {
                    let strange = Strange::Unclear(pattern.into());
                    self.strange.push((path, strange));
                }
                (Verdict::Document, Entry::Link) => self.strange.push((path, Strange::Link)),
                (_, Entry::Link) => {
                    let leads_to_folder =
                        || fs::metadata(root.join(&path)).is_ok_and(|target| target.is_dir());
                    if choice.takes_folder(&entry) && leads_to_folder() {
                        self.strange.push((path, Strange::Link));
                    }
                }
                (Verdict::Document, _) => self.strange.push((path, Strange::NoFile)),
                _ => {}
            }
        })?;
        for (file, path) in files {
            if let Some(identity) = folder.identity(&file)? {
                let device = seen.device;
                self.files.insert(path, Seen { identity, device });
            }
        }
        seen.is_complete = true;
        self.folders.insert(name.into(), seen);
        Ok(())
    }

    /// The next folder above this name that is there.
    fn folder_above(&self, name: &Path) -> Option<&SeenFolder> {
        name.ancestors()
            .skip(1)
            .find_map(|folder| self.folders.get(folder))
    }

    /// Whether somebody has taken away a file whose folder was on this device.
    /// An empty place of a share says nothing about the files on the share.
    pub fn misses(&self, name: &Path, device: u64) -> bool {
        !self.files.contains_key(name)
            && self
                .folder_above(name)
                .is_some_and(|folder| folder.is_complete && folder.device == device)
    }

    /// The same for a file whose device nobody knows, because another process
    /// saw it.
    pub fn misses_old(&self, name: &Path) -> bool {
        !self.files.contains_key(name)
            && self
                .folder_above(name)
                .is_some_and(|folder| folder.is_complete && !folder.is_empty)
    }
}

/// Looks at one file.
pub(crate) fn look_at(root: &Path, name: &Path) -> io::Result<Now> {
    let mut folder = name.parent().unwrap_or(Path::new(""));
    let mut is_parent = true;
    loop {
        match SourceFolder::open(root, folder) {
            Ok(open) => {
                let device = open.device()?;
                let file = name.file_name().unwrap_or(OsStr::new(""));
                let identity = match is_parent {
                    true => open.identity(file)?,
                    false => None,
                };
                return Ok(identity.map_or(Now::Gone(device), |identity| {
                    Now::There(Seen { identity, device })
                }));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => match folder.parent() {
                Some(above) => folder = above,
                None => return Err(error),
            },
            Err(error) => return Err(error),
        }
        is_parent = false;
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn choice(is_recursive: bool) -> Choice {
        Choice::new(["pdf"], &[], &["private".into()], is_recursive).unwrap()
    }

    fn names<'a>(names: impl Iterator<Item = &'a PathBuf>) -> Vec<&'a str> {
        let mut names: Vec<_> = names.map(|name| name.to_str().unwrap()).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_look_finds_the_documents_at_all_levels() {
        let root = tempfile::tempdir().unwrap();
        let at = |name: &str| root.path().join(name);
        for folder in [
            "Bills/2024",
            "private",
            "x/private",
            "private2",
            "@eaDir",
            "empty",
        ] {
            fs::create_dir_all(at(folder)).unwrap();
        }
        for file in [
            "a.pdf",
            "a.xyz",
            "Bills/2024/b.pdf",
            "private/c.pdf",
            "x/private/c.pdf",
            "private2/d.pdf",
            "@eaDir/e.pdf",
        ] {
            fs::write(at(file), "").unwrap();
        }
        symlink("/etc", at("link")).unwrap();
        symlink("a.pdf", at("link.pdf")).unwrap();
        symlink("a.xyz", at("link.xyz")).unwrap();
        let known = HashSet::new();
        let mut entered = Vec::new();
        let look = |is_recursive, entered: &mut Vec<PathBuf>| {
            Look::new(root.path(), &choice(is_recursive), &known, |name| {
                entered.push(name.into());
            })
            .unwrap()
        };

        let all = look(true, &mut entered);
        assert_eq!(
            names(all.files.keys()),
            ["Bills/2024/b.pdf", "a.pdf", "private2/d.pdf"]
        );
        let folders = ["", "Bills", "Bills/2024", "empty", "private2", "x"];
        assert_eq!(names(all.folders.keys()), folders);
        assert_eq!(names(entered.iter()), folders);
        assert_eq!(
            names(all.strange.iter().map(|(name, _)| name)),
            ["link", "link.pdf"]
        );

        let flat = look(false, &mut entered);
        assert_eq!(names(flat.files.keys()), ["a.pdf"]);
        assert_eq!(
            names(flat.strange.iter().map(|(name, _)| name)),
            ["link.pdf"]
        );

        let seen = all.files[Path::new("Bills/2024/b.pdf")].clone();
        let now = look_at(root.path(), "Bills/2024/b.pdf".as_ref()).unwrap();
        assert_eq!(now, Now::There(seen));
        for gone in ["Bills/b.pdf", "Bills/none/at/all/b.pdf", "b.pdf"] {
            let now = look_at(root.path(), gone.as_ref()).unwrap();
            assert!(matches!(now, Now::Gone(_)), "{gone}");
        }
        assert!(look_at(&at("missing"), "b.pdf".as_ref()).is_err());
        assert!(Look::new(&at("missing"), &choice(true), &known, |_| {}).is_err());
    }

    #[test]
    fn an_empty_place_of_a_share_says_nothing() {
        let folder = |device, is_empty| SeenFolder {
            device,
            is_empty,
            is_complete: true,
        };
        let mut look = Look::default();
        look.folders.insert("".into(), folder(1, false));
        look.folders.insert("share".into(), folder(1, true));
        let missing = Path::new("share/sub/a.pdf");
        // It was on device 2, and the share is not there now.
        assert!(!look.misses(missing, 2) && !look.misses_old(missing));
        // This one was on the disk of the root, in a folder that is gone.
        assert!(look.misses(Path::new("sub/a.pdf"), 1) && look.misses_old(Path::new("sub/a.pdf")));
        look.folders.insert("share".into(), folder(3, false));
        assert!(look.misses_old(missing));
        look.folders
            .get_mut(Path::new("share"))
            .unwrap()
            .is_complete = false;
        assert!(!look.misses(missing, 3) && !look.misses_old(missing));
    }
}
