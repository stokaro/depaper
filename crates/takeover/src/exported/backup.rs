//! A recognizable export accounts for every file. An unknown layout,
//! incomplete index or extra file leaves the whole backup in place.

use std::collections::HashSet;
use std::path::Path;

use depaper_archive::{Job, export_index};
use depaper_storage::ExportSource;
use serde::Deserialize;

use super::Mistake;
use super::fill::Batch;
use super::read::{Stop, read_all};
use super::record::Record;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    version: String,
    depaper: Option<Options>,
    #[serde(default, rename = "__crypto__", deserialize_with = "present")]
    crypto: Option<serde_json::Value>,
}

fn present<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(input).map(Some)
}

/// A key that authenticated the checksum of the previous backup also has
/// to open every protected value before that backup counts for rotation.
pub struct BackupProof {
    pub sum: String,
    pub check: Box<super::ProtectFields<'static>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    format: i64,
    split_manifest: bool,
    data_only: bool,
    #[serde(rename = "no_archive")]
    _no_archive: bool,
    #[serde(rename = "no_thumbnail")]
    _no_thumbnail: bool,
    damaged: Vec<serde::de::IgnoredAny>,
}

/// A records-only export may replace only another records-only export.
/// Import still checks the references and checksums against the database.
pub fn can_replace_backup(
    path: &Path,
    scratch: &Path,
    job: &Job,
    records_only: bool,
    unlock: impl FnOnce(&serde_json::Value) -> Option<BackupProof>,
) -> bool {
    recognize(path, scratch, job, unlock)
        .is_some_and(|previous_records_only| !records_only || previous_records_only)
}

/// Return the previous data-only setting for a recognized export.
fn recognize(
    path: &Path,
    scratch: &Path,
    job: &Job,
    unlock: impl FnOnce(&serde_json::Value) -> Option<BackupProof>,
) -> Option<bool> {
    let private = tempfile::tempdir_in(scratch).ok()?;
    let root = private.path().join("index");
    let mut files = export_index(path, &root, job.clone()).ok()?;
    let source = ExportSource::new(&root);
    let meta: Metadata = serde_json::from_reader(source.open("metadata.json").ok()?.file).ok()?;
    let proof = match (
        &meta.crypto,
        meta.depaper.as_ref().map(|options| options.format),
    ) {
        (Some(parameters), Some(3)) => Some(unlock(parameters)?),
        (Some(_), _) | (_, Some(3)) => return None,
        _ => None,
    };
    let data_only = match &meta.depaper {
        Some(own) if own.damaged.is_empty() && !meta.version.is_empty() => own.data_only,
        None if matches!(meta.version.as_str(), "3.6.0" | "3.6.1" | "3.6.2" | "3.6.3") => false,
        _ => return None,
    };
    let mut batch = Batch::new();
    let mut recognized = false;
    let mut parts = HashSet::new();
    let mut documents = 0;
    let check = |mut record: Record| {
        let invalid = || {
            Stop::Mistake(Mistake::Type {
                record: record.to_string(),
            })
        };
        if job.is_canceled() || (meta.depaper.is_none() && !record.depaper.is_empty()) {
            return Err(invalid());
        }
        match record.model.as_str() {
            "documents.document" => {
                if !record.files.contains_key("__exported_file_name__") {
                    return Err(invalid());
                }
                documents += 1;
                recognized = true;
            }
            "auth.user" | "paperless.applicationconfiguration" => recognized = true,
            _ => {}
        }
        account_for_files(&mut files, &record, data_only).ok_or_else(invalid)?;
        if let Some(proof) = &proof {
            (proof.check)(&record.model, record.pk, &mut record.fields).map_err(Stop::Mistake)?;
        }
        batch.check(record).map_err(Stop::Mistake)
    };
    let part = |name: &str| {
        if !name.ends_with("-manifest.json") || !parts.insert(name.to_owned()) {
            return Err(Mistake::Part { name: name.into() });
        }
        Ok(())
    };
    let installation = read_all(&source, check, part).ok()?;
    match (meta.depaper, installation) {
        (Some(options), Some(own)) => {
            if own.format != options.format
                || own.manifest_sum.as_ref() != proof.as_ref().map(|p| &p.sum)
                || own.version != meta.version
                || parts.len() != if options.split_manifest { documents } else { 0 }
            {
                return None;
            }
            if !data_only {
                for scan in own.scan_sources {
                    if !files.take(
                        &format!("scan_sources/{}", scan.storage_id),
                        Some(&scan.checksum),
                    ) {
                        return None;
                    }
                }
            }
        }
        (None, None) if recognized && (parts.is_empty() || parts.len() == documents) => {}
        _ => return None,
    }
    files.only(&parts).then_some(data_only)
}

fn account_for_files(
    files: &mut depaper_archive::ExportIndex,
    record: &Record,
    data_only: bool,
) -> Option<()> {
    for (key, value) in &record.files {
        // The importer can ignore some kinds of record. None of those
        // records may claim ownership of a file in a ZIP.
        if !super::files::allowed(&record.model, key) {
            return None;
        }
        let name = value.as_str()?;
        if data_only {
            continue;
        }
        let field = |key: &str| serde_json::from_str::<String>(record.fields.get(key)?.get()).ok();
        let expected = match key.as_str() {
            "__exported_file_name__" => Some(field("checksum")?),
            "__exported_archive_name__" => field("archive_checksum").filter(|s| !s.is_empty()),
            // These files are optional and can disappear before the exporter copies them.
            _ if !files.contains(name) => continue,
            _ => None,
        };
        if !files.take(name, expected.as_deref()) {
            return None;
        }
    }
    Some(())
}
