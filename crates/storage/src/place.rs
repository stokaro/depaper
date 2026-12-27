use std::fs::File;
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, Stat, fstat, mkdirat, openat, statat, unlinkat,
};
use rustix::io::Errno;
use unicode_normalization::UnicodeNormalization;

use crate::rename::sync_folder;
use crate::{Error, Refusal};

pub(crate) const OPEN_FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// Without `NONBLOCK`, a named pipe in the folder would stop the reader.
pub(crate) const OPEN_FILE: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

/// A checked name below a root folder.
///
/// The administrator may make the root a symbolic link, for example to another
/// disk. Below the root, the folders are opened one by one, each from the open
/// one before it, and no link is followed. So there is no moment between a
/// check and the use in which another program can lead Depaper out of the root.
pub(crate) struct Place<'a> {
    pub root: &'a Path,
    pub name: &'a str,
    folders: Vec<&'a str>,
    pub file: &'a str,
}

impl<'a> Place<'a> {
    pub fn new(root: &'a Path, name: &'a str) -> Result<Self, Error> {
        // The system ignores these parts too, so the same file is meant.
        let mut folders: Vec<_> = name
            .split('/')
            .filter(|part| !["", "."].contains(part))
            .collect();
        let file = folders.pop().unwrap_or_default();
        let place = Self {
            root,
            name,
            folders,
            file,
        };
        if name.starts_with('/') {
            Err(place.refused(Refusal::Absolute))
        } else if name.contains('\0') {
            Err(place.refused(Refusal::ZeroByte))
        } else if file.is_empty() {
            Err(place.refused(Refusal::Empty))
        } else if file == ".." || place.folders.contains(&"..") {
            Err(place.refused(Refusal::ParentFolder))
        } else {
            Ok(place)
        }
    }

    pub fn refused(&self, reason: Refusal) -> Error {
        Error::NameRefused {
            folder: self.root.into(),
            name: self.name.into(),
            reason,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.root.join(self.name)
    }

    /// Opens the folder that contains the file.
    pub fn open_folder(&self) -> Result<File, Error> {
        self.open_first(self.folders.len())
    }

    /// The same, and creates the folders that are missing below the root.
    pub fn create_folder(&self) -> Result<File, Error> {
        self.create_folder_with(0o777)
    }

    /// The mask of the process takes its part of the mode.
    pub fn create_folder_with(&self, mode: u32) -> Result<File, Error> {
        #[allow(
            clippy::useless_conversion,
            clippy::cast_possible_truncation,
            reason = "not on every system"
        )]
        let mode = Mode::from_raw_mode(mode as rustix::fs::RawMode);
        let mut folder = self.open_first(0)?;
        for depth in 0..self.folders.len() {
            let mut next = self.step(&folder, depth);
            if next.as_ref().is_err_and(|errno| *errno == Errno::NOENT) {
                match mkdirat(&folder, self.folders[depth], mode) {
                    // Another program can be faster. The next step looks at it.
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(errno) => return Err(Error::at(self.path_of(depth), errno)),
                }
                sync_folder(&folder).map_err(|error| Error::at(self.path_of(depth), error))?;
                next = self.step(&folder, depth);
            }
            folder = next.map_err(|errno| self.explain(&folder, depth, errno))?;
        }
        Ok(folder)
    }

    /// Removes the empty folders of this name, from the last one upward. The
    /// root stays. It is not an error when that is impossible, because an empty
    /// folder does no harm.
    pub fn remove_empty_folders(&self) {
        for depth in (0..self.folders.len()).rev() {
            if let Ok(parent) = self.open_first(depth) {
                // The system refuses this for a folder that is not empty.
                let _ = unlinkat(&parent, self.folders[depth], AtFlags::REMOVEDIR);
            }
        }
    }

    fn open_first(&self, count: usize) -> Result<File, Error> {
        let root = openat(CWD, self.root, OPEN_FOLDER, Mode::empty())
            .map_err(|errno| Error::at(self.root, errno))?;
        let mut folder = File::from(root);
        for depth in 0..count {
            folder = self
                .step(&folder, depth)
                .map_err(|errno| self.explain(&folder, depth, errno))?;
        }
        Ok(folder)
    }

    pub fn open_file(&self) -> Result<File, Error> {
        self.open_file_with(|folder, name| {
            openat(folder, name, OPEN_FILE, Mode::empty()).map(File::from)
        })
    }

    /// The same in another way. `open` gets the open folder and the name in it, and must
    /// follow no link.
    pub fn open_file_with(
        &self,
        open: impl FnOnce(&File, &str) -> Result<File, Errno>,
    ) -> Result<File, Error> {
        let folder = self.open_folder()?;
        let depth = self.folders.len();
        let file = open(&folder, self.file).map_err(|errno| self.explain(&folder, depth, errno))?;
        let stat = fstat(&file).map_err(|errno| Error::at(self.path(), errno))?;
        self.regular(stat)?;
        Ok(file)
    }

    /// Whether anything has this name in the open folder, also a broken link.
    pub fn exists(&self, folder: &File) -> Result<bool, Error> {
        match statat(folder, self.file, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(errno) => Err(Error::at(self.path(), errno)),
        }
    }

    /// The first part in which the names differ, for this place and the other
    /// one. The parts before it are the same.
    fn first_difference(&self, other: &Self) -> Option<(usize, &'a str, &'a str)> {
        let parts = |place: &Self| {
            let folders = place.folders.iter().copied();
            folders.chain([place.file]).collect::<Vec<_>>()
        };
        let (own, others) = (parts(self), parts(other));
        let mut pairs = own.iter().zip(&others).enumerate();
        let (depth, (own_part, other_part)) = pairs.find(|(_, (own, other))| own != other)?;
        (own.len() == others.len()).then_some((depth, own_part, other_part))
    }

    /// Whether the folder has both names, see [`MediaLock::tells_apart`].
    ///
    /// [`MediaLock::tells_apart`]: crate::MediaLock::tells_apart
    pub fn is_apart_from(&self, other: &Self) -> Result<bool, Error> {
        let Some((depth, own_part, other_part)) = self.first_difference(other) else {
            return Ok(false);
        };
        let folder = match self.open_first(depth) {
            Err(Error::Missing { .. }) => return Ok(false),
            folder => folder?,
        };
        let error = |errno| Error::at(self.path_of(depth), errno);
        let (mut has_own, mut has_other) = (false, false);
        for entry in Dir::read_from(&folder).map_err(error)? {
            let entry = entry.map_err(error)?;
            has_own |= entry.file_name().to_bytes() == own_part.as_bytes();
            has_other |= entry.file_name().to_bytes() == other_part.as_bytes();
        }
        if has_own || !has_other {
            return Ok(has_other);
        }
        match statat(&folder, own_part, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(false),
            Err(Errno::NOENT) => Ok(true),
            Err(errno) => Err(error(errno)),
        }
    }

    /// What is known about the file, in its open folder.
    pub fn stat(&self, folder: &File) -> Result<Stat, Error> {
        let depth = self.folders.len();
        match statat(folder, self.file, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if is_link(&stat) => Err(self.explain(folder, depth, Errno::LOOP)),
            Ok(stat) => self.regular(stat),
            Err(errno) => Err(self.explain(folder, depth, errno)),
        }
    }

    fn step(&self, folder: &File, depth: usize) -> Result<File, Errno> {
        let flags = OPEN_FOLDER | OFlags::NOFOLLOW;
        openat(folder, self.folders[depth], flags, Mode::empty()).map(File::from)
    }

    fn regular(&self, stat: Stat) -> Result<Stat, Error> {
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => Ok(stat),
            _ => Err(Error::NotAFile { path: self.path() }),
        }
    }

    /// The path of one part of the name. The last part is the file.
    fn path_of(&self, depth: usize) -> PathBuf {
        let mut path = self.root.to_path_buf();
        path.extend(self.folders.iter().chain([&self.file]).take(depth + 1));
        path
    }

    /// Finds the reason why one part of the name cannot be opened in the folder
    /// that contains it.
    fn explain(&self, folder: &File, depth: usize, errno: Errno) -> Error {
        let part = self.folders.get(depth).copied().unwrap_or(self.file);
        let path = self.path_of(depth);
        // The systems answer with different errors for a link.
        if statat(folder, part, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|stat| is_link(&stat)) {
            return self.refused(Refusal::SymbolicLink(path));
        }
        match errno {
            Errno::NOENT => match other_unicode_form(folder, part) {
                Some(found) => Error::OtherUnicodeForm {
                    found: path.with_file_name(found),
                    path,
                },
                None => Error::Missing { path: self.path() },
            },
            Errno::NOTDIR => Error::NotAFolder { path },
            _ => Error::at(path, errno),
        }
    }
}

fn is_link(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::Symlink
}

/// Looks for an entry with the same characters as `name` but other bytes.
fn other_unicode_form(folder: &File, name: &str) -> Option<String> {
    if name.is_ascii() {
        return None;
    }
    Dir::read_from(folder).ok()?.find_map(|entry| {
        let entry = entry.ok()?;
        let found = entry.file_name().to_str().ok()?;
        found.nfc().eq(name.nfc()).then(|| found.to_owned())
    })
}
