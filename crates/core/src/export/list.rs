//! The files that an export has to copy. An archive can have a million of them, so the list is
//! in a file, in the folder for the work of the export.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Lines, Seek, Write};

use super::FileToCopy;

pub(super) struct List {
    file: BufWriter<File>,
    count: u64,
}

/// Gives the files back in their order.
pub(super) struct Reader {
    lines: Lines<BufReader<File>>,
    pub count: u64,
}

impl List {
    pub fn new(file: File) -> Self {
        let file = BufWriter::new(file);
        Self { file, count: 0 }
    }

    pub fn add(&mut self, file: &FileToCopy) -> io::Result<()> {
        serde_json::to_writer(&mut self.file, file)?;
        self.count += 1;
        self.file.write_all(b"\n")
    }

    pub fn read(self) -> io::Result<Reader> {
        let mut file = self.file.into_inner()?;
        file.rewind()?;
        let lines = BufReader::new(file).lines();
        let count = self.count;
        Ok(Reader { lines, count })
    }
}

impl Iterator for Reader {
    type Item = io::Result<FileToCopy>;

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.lines.next()?;
        Some(line.and_then(|line| Ok(serde_json::from_str(&line)?)))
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
