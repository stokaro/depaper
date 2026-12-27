//! The storage area for imports: files that wait for their import.
//!
//! A file belongs to the server from the moment on when the sender has the
//! answer, and the area keeps it until the import has ended. So the area is in
//! the data folder, which survives a new container, and not in the folder for
//! temporary files.
//!
//! The name of a file is a random number. While a server writes the file, or
//! uses it as a working copy, its name ends in `.part`, and the server has a
//! lock on it. A file without this ending was promised to somebody. Only the
//! end of its import deletes it, never a cleanup that finds no record for it:
//! the database could be an older backup.

use std::collections::HashSet;
use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use depaper_storage::free_space;
use ring::digest;
use uuid::Uuid;

use crate::Error;

/// The name of the area in the data folder.
pub const FOLDER: &str = "depaper-imports";

const UNFINISHED: &str = ".part";

/// How much an incoming file leaves free on its disk. The database is often on
/// the same one, and it must not run out of space.
pub(crate) const RESERVE: u64 = 512 << 20;

/// How many bytes are written between two looks at the free space.
const LOOK: u64 = 16 << 20;

#[derive(Clone, Debug)]
pub(crate) struct Area(PathBuf);

impl Area {
    pub fn open(data: &Path) -> Result<Self, Error> {
        let folder = data.join(FOLDER);
        match DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
        {
            Ok(()) => {
                // One that was there already can be open to others. Some shares know no
                // modes, and that is no reason to import nothing.
                let _ = fs::set_permissions(&folder, Permissions::from_mode(0o700));
                Ok(Self(folder))
            }
            Err(source) => Err(Error::Files { folder, source }),
        }
    }

    /// What a failure in the area means for whoever sends a file.
    pub fn failure(&self, source: io::Error) -> Error {
        match source.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Error::NoSpace,
            _ => Error::Files {
                folder: self.0.clone(),
                source,
            },
        }
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    /// Starts a new file. Nobody else sees it, and it disappears with the
    /// value.
    pub fn create(&self) -> io::Result<Incoming> {
        let name = Uuid::new_v4().simple().to_string();
        let path = self.unfinished(&name);
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        file.lock()?;
        Ok(Incoming {
            area: self.clone(),
            name,
            file,
            path,
            sum: Sum::new(),
            looked_at: 0,
            is_kept: false,
        })
    }

    /// Opens a file that waits. A server that ended between the commit of the
    /// task and the new name leaves the first name, and a living one can give
    /// the new name at this moment.
    pub fn open_file(&self, name: &str) -> io::Result<File> {
        let path = self.path(name);
        let is_missing = |error: &io::Error| error.kind() == ErrorKind::NotFound;
        match File::open(&path) {
            Err(error) if is_missing(&error) => {}
            file => return file,
        }
        match fs::rename(self.unfinished(name), &path) {
            Err(error) if !is_missing(&error) => return Err(error),
            _ => {}
        }
        let file = File::open(&path)?;
        self.sync()?;
        Ok(file)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn unfinished(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}{UNFINISHED}"))
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        match fs::remove_file(self.path(name)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    /// Deletes a file that no task has, under both names.
    pub fn discard(&self, name: &str) -> io::Result<()> {
        match fs::remove_file(self.unfinished(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => self.delete(name),
        }
    }

    /// What is in the area. The files that a dead server was writing are locked
    /// now, so nobody finishes them any more.
    pub fn contents(&self) -> io::Result<Contents> {
        let mut contents = Contents::default();
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(part) = name.strip_suffix(UNFINISHED) else {
                // Another server can delete it at this moment.
                if let Ok(metadata) = entry.metadata() {
                    contents.finished.push((name.into(), metadata.len()));
                }
                continue;
            };
            match File::open(entry.path()) {
                Ok(file) if file.try_lock().is_ok() => {
                    contents.unfinished.push((part.into(), file));
                }
                // A living server has it.
                _ => {}
            }
        }
        Ok(contents)
    }

    /// Removes the unfinished files that no task needs, and returns their
    /// number.
    pub fn remove(&self, contents: Contents, needed: &HashSet<String>) -> usize {
        let unneeded = contents.unfinished.into_iter();
        let unneeded = unneeded.filter(|(name, _)| !needed.contains(name));
        unneeded
            .filter(|(name, _)| fs::remove_file(self.unfinished(name)).is_ok())
            .count()
    }

    /// Makes new names in the area survive a power failure.
    fn sync(&self) -> io::Result<()> {
        File::open(&self.0)?.sync_all()
    }
}

#[derive(Default)]
pub(crate) struct Contents {
    /// The names and the sizes.
    pub finished: Vec<(String, u64)>,
    unfinished: Vec<(String, File)>,
}

/// The size and the checksum of a content that arrives in pieces.
pub(crate) struct Sum {
    size: u64,
    sum: digest::Context,
}

impl Sum {
    pub fn new() -> Self {
        Self {
            size: 0,
            sum: digest::Context::new(&digest::SHA256),
        }
    }

    pub fn add(&mut self, data: &[u8]) {
        self.sum.update(data);
        self.size += data.len() as u64;
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// The SHA-256 of the content, as the database has it.
    pub fn checksum(&self) -> String {
        hex(self.sum.clone().finish().as_ref())
    }
}

/// A file that is being written.
pub(crate) struct Incoming {
    area: Area,
    name: String,
    file: File,
    path: PathBuf,
    sum: Sum,
    looked_at: u64,
    is_kept: bool,
}

impl Incoming {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.sum.size()
    }

    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        if self.size() == 0 || self.size() - self.looked_at >= LOOK {
            self.looked_at = self.size();
            let free = free_space(&self.area.0).map_err(io::Error::other)?;
            if free < RESERVE.saturating_add(LOOK.max(data.len() as u64)) {
                return Err(ErrorKind::StorageFull.into());
            }
        }
        self.file.write_all(data)?;
        self.sum.add(data);
        Ok(())
    }

    /// Copies another file.
    pub fn fill(&mut self, source: &mut impl Read, stop: impl Fn() -> bool) -> io::Result<()> {
        read_all(source, stop, |data| self.write(data))
    }

    pub fn checksum(&self) -> String {
        self.sum.checksum()
    }

    /// Makes the content and the name survive a power failure. The task can be
    /// committed after it.
    pub fn finish(&self) -> io::Result<()> {
        self.file.sync_all()?;
        self.area.sync()
    }

    /// Gives the file its final name, after the commit of its task. The import
    /// can begin before this, and gives the name itself then.
    pub fn keep(mut self) -> io::Result<()> {
        self.is_kept = true;
        match fs::rename(&self.path, self.area.path(&self.name)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            renamed => renamed.and_then(|()| self.area.sync()),
        }
    }

    /// Leaves the file alone, because nobody knows whether its task was
    /// committed. The next start finds out.
    pub fn leave(&mut self) {
        self.is_kept = true;
    }

    /// Deletes the file, also after `leave`.
    pub fn take_back(mut self) {
        self.is_kept = false;
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if !self.is_kept {
            let _ = fs::remove_file(&self.path);
        }
        let _ = self.file.unlock();
    }
}

/// The checksum of a file.
pub(crate) fn checksum(file: &mut impl Read, stop: impl Fn() -> bool) -> io::Result<String> {
    let mut sum = Sum::new();
    read_all(file, stop, |data| {
        sum.add(data);
        Ok(())
    })?;
    Ok(sum.checksum())
}

/// Reads a file in blocks of a fixed size. A stop is the error `Interrupted`.
fn read_all(
    file: &mut impl Read,
    stop: impl Fn() -> bool,
    mut take: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = vec![0; 1 << 17];
    loop {
        if stop() {
            return Err(ErrorKind::Interrupted.into());
        }
        match file.read(&mut buffer)? {
            0 => return Ok(()),
            count => take(&buffer[..count])?,
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of the text `abc`.
    const SUM: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn names(area: &Area) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&area.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn nobody_else_can_look_into_the_folder() {
        let data = tempfile::tempdir().unwrap();
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o7777;
        let area = Area::open(data.path()).unwrap();
        assert_eq!(mode(area.folder()), 0o700);
        // Somebody has changed it, or an older version has made it.
        fs::set_permissions(area.folder(), Permissions::from_mode(0o755)).unwrap();
        let area = Area::open(data.path()).unwrap();
        assert_eq!(mode(area.folder()), 0o700);
        let file = area.create().unwrap();
        assert_eq!(mode(&file.path), 0o600);
    }

    #[test]
    fn a_file_that_nobody_keeps_disappears() {
        let data = tempfile::tempdir().unwrap();
        let area = Area::open(data.path()).unwrap();
        let mut file = area.create().unwrap();
        file.write(b"abc").unwrap();
        assert_eq!(names(&area), [format!("{}.part", file.name())]);
        assert_eq!(file.checksum(), SUM);
        drop(file);
        assert_eq!(names(&area), [""; 0]);
    }

    #[test]
    fn a_file_is_found_with_both_names() {
        let data = tempfile::tempdir().unwrap();
        let area = Area::open(data.path()).unwrap();
        for is_renamed in [true, false] {
            let mut file = area.create().unwrap();
            file.write(b"abc").unwrap();
            file.finish().unwrap();
            let name = file.name().to_owned();
            if is_renamed {
                file.keep().unwrap();
            } else {
                file.leave();
            }
            let mut file = area.open_file(&name).unwrap();
            assert_eq!(checksum(&mut file, || false).unwrap(), SUM);
            assert_eq!(names(&area), [&*name]);
            area.delete(&name).unwrap();
            area.delete(&name).unwrap();
        }
        assert_eq!(names(&area), [""; 0]);
    }

    #[test]
    fn the_import_and_the_upload_can_both_give_the_name() {
        let data = tempfile::tempdir().unwrap();
        let area = Area::open(data.path()).unwrap();
        let mut file = area.create().unwrap();
        file.write(b"abc").unwrap();
        let name = file.name().to_owned();
        area.open_file(&name).unwrap();
        file.keep().unwrap();
        area.open_file(&name).unwrap();
        assert_eq!(names(&area), [name]);
        assert!(area.open_file("0f").is_err());
    }

    #[test]
    fn only_unfinished_files_of_dead_servers_are_removed() {
        let data = tempfile::tempdir().unwrap();
        let area = Area::open(data.path()).unwrap();
        let in_work = area.create().unwrap();
        let [waiting, dead, finished] = [(); 3].map(|()| area.create().unwrap());
        let [waiting_name, dead_name, finished_name] =
            [&waiting, &dead, &finished].map(|file| file.name().to_owned());
        for mut unfinished in [waiting, dead] {
            unfinished.leave();
        }
        finished.keep().unwrap();
        let needed = HashSet::from([waiting_name.clone()]);
        let contents = area.contents().unwrap();
        assert_eq!(contents.finished, [(finished_name.clone(), 0)]);
        assert_eq!(area.remove(contents, &needed), 1);
        let mut expected = vec![
            format!("{}.part", in_work.name()),
            format!("{waiting_name}.part"),
            finished_name,
        ];
        expected.sort();
        assert_eq!(names(&area), expected);
        assert!(!names(&area).contains(&format!("{dead_name}.part")));
    }
}
