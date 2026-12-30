//! A separate Tantivy index for embeddings. A commit publishes the manifest
//! and the changed documents together. Readers keep their original snapshot.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use tantivy::schema::{FAST, Field, STORED, STRING, Schema, TantivyDocument, Term, Value};
use tantivy::{
    DocAddress, Index, IndexBuilder, IndexSettings, IndexWriter, ReloadPolicy, Searcher,
};

use crate::{Error, Stamp};

const HEADER: &str = "manifest";

struct Fields {
    key: Field,
    id: Field,
    stamp: Field,
    modified: Field,
    part: Field,
    body: Field,
}

fn schema() -> (Schema, Fields) {
    let mut schema = Schema::builder();
    let fields = Fields {
        key: schema.add_text_field("key", STRING),
        id: schema.add_i64_field("id", FAST),
        stamp: schema.add_i64_field("stamp", FAST),
        modified: schema.add_i64_field("modified", FAST),
        part: schema.add_u64_field("part", FAST),
        body: schema.add_bytes_field("body", STORED),
    };
    (schema.build(), fields)
}

fn directory(path: &Path, create: bool) -> Result<(), Error> {
    if create {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if let Err(error) = builder.create(path)
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(error.into());
        }
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::Missing),
        Err(e) => return Err(e.into()),
    };
    if !metadata.is_dir() {
        return Err(Error::Outdated("outside its data folder".into()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::Outdated("accessible to other users".into()));
        }
    }
    Ok(())
}

struct Row {
    stamp: Stamp,
    parts: BTreeMap<u64, DocAddress>,
}

pub struct Snapshot {
    reader: Searcher,
    body: Field,
    header: Option<DocAddress>,
    rows: BTreeMap<i64, Row>,
}

fn invalid() -> Error {
    Error::Outdated("an invalid embedding index".into())
}

impl Snapshot {
    pub fn open(path: &Path) -> Result<Self, Error> {
        directory(path, false)?;
        if !path.join("meta.json").try_exists()? {
            return Err(Error::Missing);
        }
        Self::read(&Index::open_in_dir(path)?)
    }

    fn read(index: &Index) -> Result<Self, Error> {
        let (expected, fields) = schema();
        if index.schema() != expected {
            return Err(invalid());
        }
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?
            .searcher();
        let mut rows = BTreeMap::new();
        let mut header = None;
        for (ordinal, segment) in reader.segment_readers().iter().enumerate() {
            let parts = segment.fast_fields().u64("part")?;
            let ids = segment.fast_fields().i64("id")?;
            let stamps = segment.fast_fields().i64("stamp")?;
            let times = segment.fast_fields().i64("modified")?;
            for doc in segment.doc_ids_alive() {
                let address = DocAddress::new(ordinal as u32, doc);
                if let Some(id) = ids.first(doc) {
                    let stamp = Stamp {
                        stamp: stamps.first(doc).ok_or_else(invalid)?,
                        modified: times.first(doc).ok_or_else(invalid)?,
                    };
                    let part = parts.first(doc).ok_or_else(invalid)?;
                    let row = rows.entry(id).or_insert_with(|| Row {
                        stamp,
                        parts: BTreeMap::new(),
                    });
                    if row.stamp != stamp || row.parts.insert(part, address).is_some() {
                        return Err(invalid());
                    }
                } else if header.replace(address).is_some() {
                    return Err(invalid());
                }
            }
        }
        if rows
            .values()
            .any(|r| r.parts.keys().copied().ne(0..r.parts.len() as u64))
        {
            return Err(invalid());
        }
        Ok(Self {
            reader,
            body: fields.body,
            header,
            rows,
        })
    }

    fn bytes(&self, address: DocAddress) -> Result<Vec<u8>, Error> {
        let doc: TantivyDocument = self.reader.doc(address)?;
        let value = doc.get_first(self.body).ok_or_else(invalid)?;
        Ok(value.as_bytes().ok_or_else(invalid)?.to_vec())
    }

    pub fn manifest(&self) -> Result<Option<Vec<u8>>, Error> {
        self.header.map(|a| self.bytes(a)).transpose()
    }

    pub fn states(&self) -> impl Iterator<Item = (i64, Stamp)> + '_ {
        self.rows.iter().map(|(id, row)| (*id, row.stamp))
    }

    pub fn get(&self, id: i64, stamp: Stamp, part: u64) -> Result<Option<Vec<u8>>, Error> {
        self.rows
            .get(&id)
            .filter(|r| r.stamp == stamp)
            .and_then(|r| r.parts.get(&part))
            .map(|&address| self.bytes(address))
            .transpose()
    }
}

pub struct Writer {
    index: Index,
    writer: IndexWriter<TantivyDocument>,
    fields: Fields,
}

impl Writer {
    pub fn open(path: &Path) -> Result<Self, Error> {
        directory(path, true)?;
        let (expected, fields) = schema();
        let index = if path.join("meta.json").try_exists()? {
            let index = Index::open_in_dir(path)?;
            if index.schema() != expected {
                return Err(invalid());
            }
            index
        } else {
            if fs::read_dir(path)?.next().is_some() {
                return Err(invalid());
            }
            IndexBuilder::new()
                .schema(expected)
                .settings(IndexSettings {
                    docstore_compression: tantivy::store::Compressor::None,
                    ..IndexSettings::default()
                })
                .create_in_dir(path)?
        };
        let writer = index.writer_with_num_threads(1, crate::SMALLEST_MEMORY)?;
        Ok(Self {
            index,
            writer,
            fields,
        })
    }

    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        Snapshot::read(&self.index)
    }

    pub fn remove(&mut self, id: i64) {
        self.writer
            .delete_term(Term::from_field_text(self.fields.key, &id.to_string()));
    }

    pub fn put(&mut self, id: i64, stamp: Stamp, part: u64, data: &[u8]) -> Result<(), Error> {
        if part == 0 {
            self.remove(id);
        }
        let mut doc = TantivyDocument::default();
        doc.add_text(self.fields.key, id.to_string());
        doc.add_i64(self.fields.id, id);
        doc.add_u64(self.fields.part, part);
        doc.add_i64(self.fields.stamp, stamp.stamp);
        doc.add_i64(self.fields.modified, stamp.modified);
        doc.add_bytes(self.fields.body, data);
        self.writer.add_document(doc)?;
        Ok(())
    }

    pub fn commit(&mut self, manifest: &[u8]) -> Result<(), Error> {
        self.writer
            .delete_term(Term::from_field_text(self.fields.key, HEADER));
        let mut header = TantivyDocument::default();
        header.add_text(self.fields.key, HEADER);
        header.add_bytes(self.fields.body, manifest);
        self.writer.add_document(header)?;
        self.writer.commit()?;
        Ok(())
    }

    pub fn compact(mut self) -> Result<(), Error> {
        let segments = self.index.searchable_segment_ids()?;
        if !segments.is_empty() {
            self.writer.merge(&segments).wait()?;
        }
        self.writer.garbage_collect_files().wait()?;
        self.writer.wait_merging_threads()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commits_keep_old_readers_and_publish_the_manifest_together_with_the_data() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join("embeddings");
        assert!(matches!(Snapshot::open(&path), Err(Error::Missing)));
        let mut writer = Writer::open(&path).unwrap();
        let first = Stamp {
            stamp: 1,
            modified: 2,
        };
        let second = Stamp {
            stamp: 3,
            modified: 4,
        };
        writer.put(8, first, 0, b"April").unwrap();
        writer.commit(b"one").unwrap();
        let before = Snapshot::open(&path).unwrap();
        writer.put(8, second, 0, b"May").unwrap();
        assert_eq!(
            writer.snapshot().unwrap().manifest().unwrap().unwrap(),
            b"one"
        );
        assert!(matches!(Writer::open(&path), Err(Error::Busy)));
        writer.put(8, second, 1, b"June").unwrap();
        writer.commit(b"two").unwrap();
        writer.compact().unwrap();
        assert_eq!(before.get(8, first, 0).unwrap().unwrap(), b"April");
        let after = Snapshot::open(&path).unwrap();
        assert_eq!(after.manifest().unwrap().unwrap(), b"two");
        assert!(after.get(8, first, 0).unwrap().is_none());
        assert_eq!(after.get(8, second, 0).unwrap().unwrap(), b"May");
        assert_eq!(after.get(8, second, 1).unwrap().unwrap(), b"June");
        assert_eq!(after.states().collect::<Vec<_>>(), [(8, second)]);
    }
}
