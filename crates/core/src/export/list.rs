//! The files that an export has to copy. An archive can have a million of them, so the list is
//! in a file, in the folder for the work of the export.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Lines, Seek, Write};

use super::FileToCopy;
use crate::{
    Secret,
    random::random_text,
    secret::{Place, Seal, is_sealed},
};

/// A bundle's source path can grant access. Keep the work list private
/// even if a process stops and leaves the file on the backup share.
fn place(file: &FileToCopy) -> Place {
    Place::new(
        "depaper.export.list",
        0,
        "path",
        &[file.owner.as_str().into(), file.name.as_str().into()],
    )
}

pub(super) struct List {
    key: Option<Seal>,
    file: BufWriter<File>,
    count: u64,
}

/// Gives the files back in their order.
pub(super) struct Reader {
    key: Option<Seal>,
    lines: Lines<BufReader<File>>,
    pub count: u64,
}

impl List {
    pub fn new(file: File) -> Self {
        let file = BufWriter::new(file);
        Self {
            file,
            count: 0,
            key: None,
        }
    }

    pub fn add(&mut self, file: &FileToCopy) -> io::Result<()> {
        if file.folder == depaper_storage::Folder::ShareLinkBundles
            && let Some(path) = &file.path
        {
            if self.key.is_none() {
                self.key = Some(Seal::new(&random_text().map_err(io::Error::other)?));
            }
            let key = self.key.as_ref().expect("the list has a key");
            let mut stored = file.clone();
            stored.path = Some(
                key.close(&Secret::new(path.clone()), &place(file))
                    .map_err(io::Error::other)?,
            );
            serde_json::to_writer(&mut self.file, &stored)?;
        } else {
            serde_json::to_writer(&mut self.file, file)?;
        }
        self.count += 1;
        self.file.write_all(b"\n")
    }

    pub fn read(self) -> io::Result<Reader> {
        let mut file = self.file.into_inner()?;
        file.rewind()?;
        let lines = BufReader::new(file).lines();
        let count = self.count;
        Ok(Reader {
            lines,
            count,
            key: self.key,
        })
    }
}

impl Iterator for Reader {
    type Item = io::Result<FileToCopy>;

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.lines.next()?;
        Some(line.and_then(|line| {
            let mut file: FileToCopy = serde_json::from_str(&line)?;
            if file.folder == depaper_storage::Folder::ShareLinkBundles
                && let Some(path) = &file.path
            {
                let invalid = || {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "cannot read a private path in the export list",
                    )
                };
                let key = self
                    .key
                    .as_ref()
                    .filter(|_| is_sealed(path))
                    .ok_or_else(invalid)?;
                let clear = key.open(path, &place(&file)).map_err(|_| invalid())?;
                file.path = Some(clear.expose().to_owned());
            }
            Ok(file)
        }))
    }
}

/// A folder of the media folder in the list.
pub(super) mod folder {
    use depaper_storage::Folder;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde wants it")]
    pub fn serialize<S: Serializer>(folder: &Folder, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(folder.path())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Folder, D::Error> {
        let path = String::deserialize(deserializer)?;
        let mut folders = Folder::ALL.into_iter();
        let folder = folders.find(|folder| folder.path() == path);
        folder.ok_or_else(|| D::Error::custom("an unknown folder"))
    }
}

#[cfg(test)]
mod tests {
    use depaper_storage::Folder;

    use super::*;

    #[test]
    fn a_private_bundle_path_stays_private_in_the_work_list() {
        let file = tempfile::tempfile().unwrap();
        let mut copy = file.try_clone().unwrap();
        let mut list = List::new(file);
        let bundle = FileToCopy {
            document: None,
            folder: Folder::ShareLinkBundles,
            path: Some("private-link-token.zip".into()),
            name: "share_link_bundles/bundle-31.zip".into(),
            checksum: None,
            owner: "31".into(),
        };
        list.add(&bundle).unwrap();
        let mut reader = list.read().unwrap();
        let content = std::io::read_to_string(&mut copy).unwrap();
        assert!(!content.contains("private-link-token"));
        copy.rewind().unwrap();
        assert_eq!(reader.next().unwrap().unwrap(), bundle);
    }

    #[test]
    fn a_list_gives_back_what_it_got() {
        let mut list = List::new(tempfile::tempfile().unwrap());
        let files = Folder::ALL.map(|folder| FileToCopy {
            document: Some(5),
            folder,
            path: Some("2024/line\nbreak \"ü\".pdf".into()),
            name: "a.pdf".into(),
            checksum: None,
            owner: "5".into(),
        });
        for file in &files {
            list.add(file).unwrap();
        }
        let read = list.read().unwrap();
        assert_eq!(read.count, u64::try_from(files.len()).unwrap());
        assert_eq!(read.collect::<Result<Vec<_>, _>>().unwrap(), files);
    }
}
