//! What the last export says about the files that are in the target.
//!
//! A name gets another owner when a document goes, or when somebody changes a title. The file
//! there is the one of the old owner then, and its size and its time can be the same by chance.
//! So an export believes them only if the name had the same owner in the last export.

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use depaper_storage::{ExportFolder, is_sha256};
use serde::Deserialize;
use serde::de::{Deserializer as _, IgnoredAny, SeqAccess, Visitor};
use serde_json::{Deserializer, Map, Value};

use super::names::{MAIN_MANIFEST, sum_of};
use super::record::OWN;

/// More of a foreign file is not read to find its first record.
const MOST: u64 = 16 << 20;

/// An archive can have a million files, so it keeps only a sum of each name and its owner.
pub(super) struct Known(HashSet<[u8; 16]>);

/// The parts of a record that are needed here. Everything else is skipped, and not kept.
#[derive(Deserialize)]
struct Seen {
    model: String,
    pk: Value,
    fields: SeenFields,
    #[serde(rename = "__exported_file_name__")]
    original: Option<String>,
    #[serde(rename = "__exported_archive_name__")]
    archive: Option<String>,
    #[serde(rename = "__exported_thumbnail_name__")]
    thumbnail: Option<String>,
    #[serde(rename = "__exported_share_link_bundle_name__")]
    bundle: Option<String>,
    #[serde(rename = "__exported_logo_name__")]
    logo: Option<String>,
}

/// Other records can have fields with these names, and with other values.
#[derive(Deserialize)]
struct SeenFields {
    #[serde(default)]
    checksum: Value,
    #[serde(default)]
    archive_checksum: Value,
    #[serde(default)]
    file: Value,
    #[serde(default)]
    sha256: Value,
    /// Only the record of the installation has them.
    #[serde(default)]
    scan_sources: Value,
}

/// The owner of the files of one version of a document. New files have another one.
pub(super) fn document(id: i64, checksum: &str, archive_checksum: Option<&str>) -> String {
    format!("{id} {checksum} {}", archive_checksum.unwrap_or_default())
}

fn key(name: &str, owner: &str) -> [u8; 16] {
    sum_of(&format!("{owner}\n{name}"))
}

impl Known {
    /// `last` is what the last export has said about itself. An export of another program does
    /// not say whether its files were written with it, and neither does one that has stopped
    /// in its last step. Then nothing is known, and the files are compared by their content.
    pub fn read(folder: &ExportFolder, last: &Value) -> Self {
        let own = &last[OWN];
        if folder.is_mixed() || !own.is_object() || own["data_only"] != false {
            return Self(HashSet::new());
        }
        let mut known = Self(HashSet::new());
        let read = known.add(folder.path(), MAIN_MANIFEST);
        match read {
            Ok(()) => known,
            Err(_) => Self(HashSet::new()),
        }
    }

    /// Whether the file with this name was the one of this owner.
    pub fn has(&self, name: &str, owner: &str) -> bool {
        self.0.contains(&key(name, owner))
    }

    fn add(&mut self, root: &Path, manifest: &str) -> io::Result<()> {
        let mut parts = Vec::new();
        let file = BufReader::new(File::open(root.join(manifest))?);
        let each = Each(|seen: Seen| {
            if let ("depaper.documentmanifest", Some(file)) =
                (seen.model.as_str(), seen.fields.file.as_str())
            {
                parts.push(file.to_owned());
            }
            self.add_files(&seen);
        });
        Deserializer::from_reader(file).deserialize_seq(each)?;
        // Each document can have its own file, and no other file is in one of them.
        for part in parts {
            let file = BufReader::new(File::open(root.join(part))?);
            let each = Each(|seen: Seen| self.add_files(&seen));
            Deserializer::from_reader(file).deserialize_seq(each)?;
        }
        Ok(())
    }

    fn add_files(&mut self, seen: &Seen) {
        let owner = match (seen.model.as_str(), &seen.pk, &seen.fields.checksum) {
            ("documents.document", Value::Number(id), Value::String(checksum)) => {
                let archive = seen.fields.archive_checksum.as_str();
                document(id.as_i64().unwrap_or_default(), checksum, archive)
            }
            (_, id, _) => id.to_string(),
        };
        let Seen {
            original,
            archive,
            thumbnail,
            bundle,
            logo,
            ..
        } = seen;
        let names = [original, archive, thumbnail, bundle, logo];
        let names = names.into_iter().flatten();
        self.0.extend(names.map(|name| key(name, &owner)));
    }
}

/// Gives the names and the SHA-256 checksums that the manifest of an export has, also of one of
/// paperless-ngx. Files without a checksum are not in it.
pub(super) fn each_checksum(
    root: &Path,
    metadata: &Value,
    take: &mut dyn FnMut(&str, &str),
) -> io::Result<()> {
    let mut take = |name: &str, checksum: &str| {
        if is_sha256(checksum) {
            take(name, checksum);
        }
    };
    // The manifest has the checksum of the database for them, and the file has another one.
    for file in metadata[OWN]["damaged"].as_array().into_iter().flatten() {
        if let (Some(name), Some(checksum)) = (file["name"].as_str(), file["sha256"].as_str()) {
            take(name, checksum);
        }
    }
    let mut parts = Vec::new();
    let mut each = |seen: Seen| {
        let fields = &seen.fields;
        match seen.model.as_str() {
            "documents.document" => {
                for (name, checksum) in [
                    (&seen.original, &fields.checksum),
                    (&seen.archive, &fields.archive_checksum),
                ] {
                    if let (Some(name), Some(checksum)) = (name, checksum.as_str()) {
                        take(name, checksum);
                    }
                }
            }
            "depaper.documentmanifest" => {
                if let (Some(name), Some(checksum)) = (fields.file.as_str(), fields.sha256.as_str())
                {
                    take(name, checksum);
                    parts.push(name.to_owned());
                }
            }
            "depaper.installation" => {
                for scan in fields.scan_sources.as_array().into_iter().flatten() {
                    if let (Some(id), Some(checksum)) =
                        (scan["storage_id"].as_str(), scan["checksum"].as_str())
                    {
                        take(&format!("scan_sources/{id}"), checksum);
                    }
                }
            }
            _ => {}
        }
    };
    let file = BufReader::new(File::open(root.join(MAIN_MANIFEST))?);
    Deserializer::from_reader(file).deserialize_seq(Each(&mut each))?;
    for part in parts {
        let file = BufReader::new(File::open(root.join(part))?);
        let documents = Each(|seen: Seen| {
            let checksums = [
                (&seen.original, &seen.fields.checksum),
                (&seen.archive, &seen.fields.archive_checksum),
            ];
            for (name, checksum) in checksums {
                if let ("documents.document", Some(name), Some(checksum)) =
                    (seen.model.as_str(), name, checksum.as_str())
                {
                    take(name, checksum);
                }
            }
        });
        Deserializer::from_reader(file).deserialize_seq(documents)?;
    }
    Ok(())
}

/// Gives each record of an array to a function, so that not all of them are in the memory.
struct Each<F>(F);

impl<'de, F: FnMut(Seen)> Visitor<'de> for Each<F> {
    type Value = ();

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("an array of records")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut records: A) -> Result<(), A::Error> {
        while let Some(record) = records.next_element()? {
            (self.0)(record);
        }
        Ok(())
    }
}

/// Whether a file is an array of records, as an export has it. Many a program has a file with
/// the name `manifest.json`.
pub(super) fn is_manifest(path: &Path) -> bool {
    #[derive(Deserialize)]
    struct First {
        #[serde(rename = "model")]
        _model: String,
        #[serde(rename = "pk")]
        _pk: IgnoredAny,
        #[serde(rename = "fields")]
        _fields: Map<String, Value>,
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut file = BufReader::new(file.take(MOST));
    loop {
        let sign = match file.fill_buf() {
            Ok([sign, ..]) => *sign,
            _ => return false,
        };
        file.consume(1);
        match sign {
            b'[' => break,
            sign if sign.is_ascii_whitespace() => {}
            _ => return false,
        }
    }
    let mut records = Deserializer::from_reader(file).into_iter::<First>();
    matches!(records.next(), Some(Ok(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_list_of_records_is_a_manifest() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(MAIN_MANIFEST);
        for (text, is_one) in [
            (r#"[{"model": "auth.group", "pk": 1, "fields": {}}]"#, true),
            (
                "\n [\n{\"fields\": {\"a\": 1}, \"pk\": \"x\", \"model\": \"a.b\", \"c\": 1}, {",
                true,
            ),
            (r#"{"name": "a web application", "icons": []}"#, false),
            (r#"[{"model": "a camera", "pk": 1}]"#, false),
            (r#"[{"model": "a.b", "pk": 1, "fields": []}]"#, false),
            (r#"["model", "pk", "fields"]"#, false),
            ("[]", false),
            ("[", false),
            ("", false),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(is_manifest(&path), is_one, "{text}");
        }
        assert!(!is_manifest(&folder.path().join("nothing.json")));
    }
}
