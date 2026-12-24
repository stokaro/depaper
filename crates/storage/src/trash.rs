use std::io;
use std::path::PathBuf;

use crate::checksum::{CopyError, copy};
use crate::place::Place;
use crate::rename::sync_folder;
use crate::write::{refuse_temporary, remove_leftovers_in, rename};
use crate::{Error, Folder, MediaLock};

/// The longest name in bytes on the usual file systems.
const LONGEST_NAME: usize = 255;

/// The folder of the administrator for the originals of removed documents. It
/// has no folders below it, and it can be on another disk than the media folder.
///
/// Depaper only adds files here. It never replaces or deletes one, except its
/// own unfinished copies.
#[derive(Clone, Debug)]
pub struct TrashFolder {
    root: PathBuf,
}

impl TrashFolder {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// A name that nobody has here: the last part of `path`, or the same with
    /// `_01`, `_02` and so on before the extension.
    pub fn free_name(&self, path: &str) -> Result<String, Error> {
        let name = Place::new(&self.root, path)?.file;
        let mut number = 0;
        loop {
            let name = numbered(name, number);
            let place = Place::new(&self.root, &name)?;
            if !place.exists(&place.open_folder()?)? {
                return Ok(name);
            }
            number += 1;
        }
    }

    /// Whether a file here has the content with this SHA-256 checksum. Nothing
    /// means that the name is free. If the content is the same, it is safe on
    /// the disk when this returns.
    pub fn has(&self, name: &str, sha256: &str) -> Result<Option<bool>, Error> {
        let place = Place::new(&self.root, name)?;
        let folder = place.open_folder()?;
        if !place.exists(&folder)? {
            return Ok(None);
        }
        let failed = |source| Error::at(place.path(), source);
        let mut file = place.open_file()?;
        let content = copy(&mut file, &mut io::sink());
        let content = content
            .map_err(|(CopyError::Read(source) | CopyError::Write(source))| failed(source))?;
        if content.sha256 != sha256 {
            return Ok(Some(false));
        }
        file.sync_all().map_err(failed)?;
        sync_folder(&folder).map_err(failed)?;
        Ok(Some(true))
    }

    /// Moves a file of the media folder here, and removes the folders that are
    /// empty then.
    ///
    /// After an error, the file is still in the media folder. After an
    /// interruption, it is there, here, or in both places. On another disk, the
    /// copy is complete before the old file goes.
    pub fn take(
        &self,
        lock: &MediaLock,
        folder: Folder,
        path: &str,
        name: &str,
    ) -> Result<(), Error> {
        let media = lock.media.folder(folder);
        let from = Place::new(&media, path)?;
        let to = Place::new(&self.root, name)?;
        refuse_temporary(&to)?;
        let from_folder = from.open_folder()?;
        let file = from.stat(&from_folder)?;
        rename(&from, &from_folder, &file, &to, &to.open_folder()?)?;
        from.remove_empty_folders();
        Ok(())
    }

    /// Deletes the unfinished copies of an interrupted process, and looks at
    /// nothing below the folder. The lock says that no copy runs now.
    pub fn remove_leftovers(&self, _lock: &MediaLock) -> Result<u64, Error> {
        remove_leftovers_in(&self.root)
    }
}

fn numbered(name: &str, number: u32) -> String {
    if number == 0 {
        return name.into();
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let end = format!("_{number:02}{extension}");
    let longest = LONGEST_NAME.saturating_sub(end.len());
    let stem = &stem[..stem.floor_char_boundary(longest)];
    format!("{stem}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_comes_before_the_extension() {
        for (name, number, expected) in [
            ("Rent.pdf", 0, "Rent.pdf"),
            ("Rent.pdf", 1, "Rent_01.pdf"),
            ("Rent.pdf", 100, "Rent_100.pdf"),
            ("photos.tar.gz", 2, "photos.tar_02.gz"),
            ("Rent", 1, "Rent_01"),
            (".pdf", 1, ".pdf_01"),
        ] {
            assert_eq!(numbered(name, number), expected);
        }
    }

    #[test]
    fn a_long_name_stays_within_the_limit() {
        let name = format!("{}.pdf", "ü".repeat(125));
        assert_eq!(name.len(), 254);
        let numbered = numbered(&name, 1);
        assert!(numbered.len() <= LONGEST_NAME, "{}", numbered.len());
        assert!(numbered.ends_with("ü_01.pdf"));
    }
}
