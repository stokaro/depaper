//! Describes a ZIP file by the files in it. Two programs never write the same
//! bytes.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use arcforge_sdk::{Archive, CreateOptions, EntryKind, ExtractOptions, Job, OpenOptions, create};

/// One file in a ZIP file.
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub content: Vec<u8>,
    pub is_compressed: bool,
}

pub type Entries = BTreeMap<String, Entry>;

/// The size of the part at the end of a ZIP file that has no comment.
const END: usize = 22;

/// Fails when the file is damaged, and also when there is something after its
/// end. Many programs would read such a file without a word.
pub fn read(content: &[u8]) -> Result<Entries> {
    let end = content.len().checked_sub(END).map(|end| &content[end..]);
    ensure!(
        end.is_some_and(|end| end.starts_with(b"PK\x05\x06") && end.ends_with(&[0, 0])),
        "it does not end where a ZIP file ends"
    );
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("a.zip");
    std::fs::write(&file, content)?;
    let job = Job::new();
    let archive = Archive::open(&file, &OpenOptions::default(), &job)?;
    let folder = directory.path().join("content");
    let summary = archive.extract(&folder, &ExtractOptions::default(), &job)?;
    ensure!(summary.verified, "a file in it has a wrong checksum");
    let mut entries = Entries::new();
    for entry in archive.entries() {
        if entry.kind == EntryKind::Directory {
            continue;
        }
        let content = std::fs::read(folder.join(&entry.path))
            .with_context(|| format!("{} cannot be read", entry.path))?;
        let entry_of_file = Entry {
            content,
            is_compressed: entry.compressed_size != entry.size,
        };
        if entries.insert(entry.path.clone(), entry_of_file).is_some() {
            bail!("it has two files {}", entry.path);
        }
    }
    Ok(entries)
}

/// Makes a ZIP file. All its files are compressed, or none is.
pub fn write(entries: &Entries) -> Result<Vec<u8>> {
    let directory = tempfile::tempdir()?;
    let folder = directory.path().join("content");
    std::fs::create_dir(&folder)?;
    for (name, entry) in entries {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        std::fs::write(file, &entry.content)?;
    }
    let inputs = std::fs::read_dir(&folder)?.map(|entry| Ok(entry?.path()));
    let inputs = inputs.collect::<Result<Vec<_>>>()?;
    let level = if entries.values().any(|entry| entry.is_compressed) {
        9
    } else {
        0
    };
    let file = directory.path().join("a.zip");
    let options = CreateOptions::default().with_level(level);
    create(&inputs, &file, &options, &Job::new())?;
    Ok(std::fs::read(file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(is_compressed: bool) -> Entries {
        let entry = |text: &str| Entry {
            content: text.repeat(100).into_bytes(),
            is_compressed,
        };
        Entries::from([
            ("one.txt".into(), entry("one")),
            ("folder/zwei \u{fc}.txt".into(), entry("two")),
        ])
    }

    #[test]
    fn a_zip_file_gives_its_files_back() {
        for is_compressed in [false, true] {
            let entries = entries(is_compressed);
            assert_eq!(read(&write(&entries).unwrap()).unwrap(), entries);
        }
    }

    #[test]
    fn a_damaged_file_is_not_read() {
        let good = write(&entries(false)).unwrap();
        let mut wrong_content = good.clone();
        let place = good.windows(6).position(|part| part == b"oneone").unwrap();
        wrong_content[place] = b'O';
        for bad in [
            b"PK\x03\x04".to_vec(),
            [good.as_slice(), b"more"].concat(),
            [good.as_slice(), &[0; 30]].concat(),
            good[..good.len() - 30].to_vec(),
            wrong_content,
        ] {
            assert!(read(&bad).is_err());
        }
    }
}
