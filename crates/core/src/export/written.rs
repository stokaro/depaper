//! The list of the files that exports have written into a folder.
//!
//! A deletion needs a proof that a file is from an export, and has not changed since. The
//! manifest has checksums for documents only, and not for a thumbnail or the logo. So each
//! export into a folder leaves a list with the checksum of every file. It has the files of
//! earlier exports too that are still there, because not every export deletes them.
//!
//! The form is the one of `sha256sum`, so anybody can check a backup with it.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufWriter, Seek, Write};
use std::path::PathBuf;

use depaper_storage::{
    Error as StorageError, ExportFile, ExportFolder, OldFiles, StoredFile, each_written,
    written_line,
};
use serde_json::{Value, json};

use super::known::each_checksum;
use super::names::{Names, sum_of};
use super::record::OWN;
use super::{Error, at_target};

/// Somebody can have a list of their own with a usual name like `SHA256SUMS`.
pub(super) const WRITTEN: &str = "depaper-files.sha256";

/// The key of the checksum of the list in the metadata. A list without it could be from
/// anybody, and the names in it could be those of other files.
const PROOF: &str = "files_sha256";

/// The list of the last export, if it is certainly from there.
pub(super) struct LastList(Option<File>);

impl LastList {
    /// `last` is what the last export has said about itself. An export that was killed in its
    /// last step can have replaced the list, and not yet what it says about it.
    pub fn read(folder: &ExportFolder, last: &Value) -> Self {
        let mut proofs: Vec<_> = last[OWN][PROOF]
            .as_str()
            .map(String::from)
            .into_iter()
            .collect();
        let noted = folder.each_placed(&mut |name, sha256| {
            if name == WRITTEN {
                proofs.push(sha256.into());
            }
        });
        let open = || {
            noted.ok()?;
            let mut file = File::open(folder.path().join(WRITTEN)).ok()?;
            let content = StoredFile::copy_from(&mut file, &mut io::sink()).ok()?;
            proofs.contains(&content.sha256).then_some(file)
        };
        Self(if proofs.is_empty() { None } else { open() })
    }

    pub fn is_there(&self) -> bool {
        self.0.is_some()
    }

    fn each(&mut self, take: &mut dyn FnMut(&str, &str)) -> io::Result<()> {
        let Some(file) = &mut self.0 else {
            return Ok(());
        };
        file.rewind()?;
        each_written(file, take)
    }
}

/// The list of this export. A ZIP file has none, because nobody deletes a part of it.
pub(super) struct Written(Option<Lines>);

struct Lines {
    path: PathBuf,
    file: BufWriter<File>,
    /// These files stay as they are, and nobody has read them now. The last list has their
    /// checksums.
    unread: HashSet<[u8; 16]>,
}

impl Written {
    pub fn new(folder: &ExportFolder, is_wanted: bool) -> Result<Self, Error> {
        if !is_wanted {
            return Ok(Self(None));
        }
        let (path, file) = folder.create()?;
        Ok(Self(Some(Lines {
            path,
            file: BufWriter::new(file),
            unread: HashSet::new(),
        })))
    }

    /// This export has the file. Without a checksum, it is the one that was there before.
    pub fn add(&mut self, name: &str, sha256: Option<&str>) -> io::Result<()> {
        let Some(lines) = &mut self.0 else {
            return Ok(());
        };
        match sha256 {
            Some(sha256) => lines.file.write_all(written_line(name, sha256).as_bytes()),
            None => {
                lines.unread.insert(sum_of(name));
                Ok(())
            }
        }
    }

    /// Adds the files of earlier exports that are still there. The second value is for the
    /// deletion. `gone` has the names that this export takes away itself.
    pub fn finish(
        self,
        folder: &ExportFolder,
        names: Names,
        mut last: LastFiles,
        gone: &[String],
    ) -> Result<(Option<(ExportFile, String)>, Old), Error> {
        let mut old = Old::new(names);
        let Some(mut lines) = self.0 else {
            return Ok((None, old));
        };
        let gone: HashSet<_> = gone.iter().map(|name| old.needed.key(name)).collect();
        last.each(folder, |name, sha256| {
            if gone.contains(&old.needed.key(name)) || !old.needed.has(name) {
                match folder.look(name) {
                    Ok(None) => old.add_folders(name),
                    // Perhaps only this run cannot read it.
                    Ok(Some(_))
                    | Err(StorageError::PermissionDenied { .. } | StorageError::Io { .. }) => {
                        old.add(name, sha256);
                    }
                    // A folder, a link, or a name that leads out of the target.
                    Err(_) => {}
                }
            }
        });
        let mut ended = Ok(());
        let mut has_line = HashSet::new();
        last.each(folder, |name, sha256| {
            let key = old.needed.key(name);
            let is_needed = old.needed.has(name) && !gone.contains(&key);
            let is_wanted = match is_needed {
                true => lines.unread.remove(&sum_of(name)),
                false => old.names.contains(&key) && !has_line.contains(&key),
            };
            if ended.is_err() || !is_wanted {
                return;
            }
            // A killed export can have given the name another content. The file says which.
            if old.doubled.contains(&key)
                && let Ok(content) = folder.read(name)
                && content.sha256 != sha256
            {
                return;
            }
            has_line.insert(key);
            ended = lines.file.write_all(written_line(name, sha256).as_bytes());
        });
        ended.map_err(|error| at_target(folder, error))?;
        let file = lines.file.into_inner();
        let file = file.map_err(|error| at_target(folder, error.into_error()))?;
        let list = folder.seal(lines.path, &file)?;
        let sha256 = list.sha256().unwrap_or_default();
        Ok((Some((list, sha256)), old))
    }

    /// What the metadata say about the list.
    pub fn proof(sha256: &str) -> (&'static str, Value) {
        (PROOF, json!(sha256))
    }
}

/// Everything that the last exports say about their files.
pub(super) struct LastFiles {
    pub list: LastList,
    /// The metadata of the last one.
    pub metadata: Value,
}

impl LastFiles {
    /// Without a list, the manifest has the checksums of the documents. The notes come last,
    /// because they can be older than the list.
    fn each(&mut self, folder: &ExportFolder, mut take: impl FnMut(&str, &str)) {
        // An unreadable part gives fewer names, so fewer files go. That is safe.
        let read = self.list.each(&mut take);
        if !self.list.is_there() || read.is_err() {
            let _ = each_checksum(folder.path(), &self.metadata, &mut take);
        }
        let _ = folder.each_placed(&mut take);
    }
}

/// The files of earlier exports that this one does not need. An archive can have a million, so
/// this keeps only a sum of each name, and one of the name with the checksum.
pub(super) struct Old {
    needed: Names,
    names: HashSet<[u8; 16]>,
    files: HashSet<[u8; 16]>,
    /// The folders of these files, also of files that are gone already.
    folders: HashSet<[u8; 16]>,
    /// Names with more than one checksum.
    doubled: HashSet<[u8; 16]>,
}

impl Old {
    fn new(needed: Names) -> Self {
        Self {
            needed,
            names: HashSet::new(),
            files: HashSet::new(),
            folders: HashSet::new(),
            doubled: HashSet::new(),
        }
    }

    fn add(&mut self, name: &str, sha256: &str) {
        let key = self.needed.key(name);
        let is_known = !self.names.insert(key);
        let is_new = self.files.insert(both(key, sha256));
        if is_known && is_new {
            self.doubled.insert(key);
        }
        self.add_folders(name);
    }

    fn add_folders(&mut self, name: &str) {
        for (slash, _) in name.match_indices('/') {
            self.folders.insert(self.needed.key(&name[..slash]));
        }
    }
}

fn both(name: [u8; 16], sha256: &str) -> [u8; 16] {
    sum_of(&format!("{sha256} {name:?}"))
}

impl OldFiles for Old {
    fn is_needed(&self, name: &str) -> bool {
        self.needed.has(name)
    }

    fn has_name(&self, name: &str) -> bool {
        self.names.contains(&self.needed.key(name))
    }

    fn has_file(&self, name: &str, sha256: &str) -> bool {
        self.files.contains(&both(self.needed.key(name), sha256))
    }

    fn has_folder(&self, name: &str) -> bool {
        self.folders.contains(&self.needed.key(name))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Many a disk takes `Rent` and `RENT` for one name.
    #[test]
    fn another_case_of_a_name_does_not_lose_the_proof() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        fs::write(target.path().join("Rent.webp"), "old").unwrap();
        let sha256 = folder.read("Rent.webp").unwrap().sha256;
        let mut list = tempfile::tempfile().unwrap();
        list.write_all(written_line("Rent.webp", &sha256).as_bytes())
            .unwrap();
        let last = LastFiles {
            list: LastList(Some(list)),
            metadata: Value::Null,
        };
        let mut names = Names::new(false);
        names.keep("RENT.webp");
        let written = Written::new(&folder, true).unwrap();
        let (list, old) = written
            .finish(&folder, names, last, &["RENT.webp".into()])
            .unwrap();
        assert!(old.has_file("Rent.webp", &sha256) && old.has_file("RENT.webp", &sha256));
        // The line stays until the file is gone.
        let expected = written_line("Rent.webp", &sha256);
        let expected = StoredFile::copy_from(&mut expected.as_bytes(), &mut io::sink());
        assert_eq!(list.unwrap().1, expected.unwrap().sha256);
    }
}
