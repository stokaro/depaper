//! Reads all manifests of an export into the temporary database.

use depaper_storage::{Entry, ExportSource, SourceFolder};
use std::io::{BufReader, Read};
use std::path::PathBuf;

use depaper_database::DatabaseSettings;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use super::Mistake;
use super::fill::Tables;
use super::record::{self, Failure, Record};
use crate::Error;

const MAIN_MANIFEST: &str = "manifest.json";

/// The version of the format that this program can read. A newer one says something that nobody
/// here knows.
const FORMAT: i64 = 3;

/// So many records wait for the database. A text can have some megabytes.
const WAITING: usize = 16;

/// Only a canonical UUID can be part of a scan's file name.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExportedScan {
    pub storage_id: String,
    pub filename: String,
    pub sender_id: Option<i64>,
    pub checksum: String,
    pub parts: i32,
    pub complete: bool,
    pub created_at: i64,
    pub finished_at: Option<i64>,
    pub trigger_source: String,
}

impl ExportedScan {
    fn valid(&self) -> bool {
        uuid::Uuid::parse_str(&self.storage_id).is_ok_and(|id| id.to_string() == self.storage_id)
            && self.checksum.len() == 64
            && self.checksum.bytes().all(|b| b.is_ascii_hexdigit())
            && self.parts >= 0
            && (!self.complete || self.parts > 0)
            && !self.filename.is_empty()
            && !self.filename.contains(['/', '\\', '\0', '\r', '\n'])
    }
}

/// The first record of an export of Depaper.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Installation {
    /// From the bytes that actually reached the parser, never from a second open.
    #[serde(skip)]
    pub manifest_sum: Option<String>,
    pub format: i64,
    #[serde(default)]
    pub version: serde_json::Value,
    /// No later document may get the number of one that is gone.
    pub last_document_id: i64,
    #[serde(default)]
    pub scan_sources: Vec<ExportedScan>,
}

/// The manifest of one document, in a file of its own.
#[derive(Debug, Deserialize)]
struct Part {
    file: String,
    sha256: String,
}

/// What the records are now.
pub struct Exported {
    /// The temporary database, for a `Snapshot`.
    pub database: DatabaseSettings,
    /// Nothing if the export is from paperless-ngx.
    pub installation: Option<Installation>,
}

/// Checks a record by model and primary key and replaces the mail credentials in memory.
pub type ProtectFields<'a> = dyn Fn(
        &str,
        i64,
        &mut std::collections::BTreeMap<String, Box<serde_json::value::RawValue>>,
    ) -> Result<(), Mistake>
    + Sync
    + 'a;

/// `open` opens a file of the export by its name, and refuses one that is outside. `file` is the
/// place for the temporary database.
pub async fn read(
    source: ExportSource,
    file: PathBuf,
    protect: Option<&ProtectFields<'_>>,
    omit_links: bool,
) -> Result<Exported, Error> {
    let mut tables = Tables::create(file).await?;
    let (sender, mut records) = mpsc::channel(WAITING);
    let reader = tokio::task::spawn_blocking(move || {
        let send = |record| sender.blocking_send(record).map_err(|_| Stop::NobodyWaits);
        read_all(&source, send, |_| Ok(()))
    });
    let mut mistake = None;
    let mut has_first_file = false;
    while let Some(mut record) = records.recv().await {
        if omit_links
            && matches!(
                record.model.as_str(),
                "documents.sharelink" | "documents.sharelinkbundle"
            )
        {
            continue;
        }
        if let Some(protect) = protect
            && let Err(error) = protect(&record.model, record.pk, &mut record.fields)
        {
            mistake = Some(error);
            break;
        }
        has_first_file |=
            record.model == "documents.sharelink" && record.depaper.contains_key("first_file");
        if let Err(error) = tables.add(record) {
            mistake = Some(error);
            break;
        }
        if tables.is_full() {
            tables.write().await?;
        }
    }
    // The reader ends when nobody takes its records any more.
    drop(records);
    let installation = reader
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
    if let Some(mistake) = mistake {
        return Err(mistake.into());
    }
    let installation = installation?;
    // Without the installation record the importer would skip the file choice.
    if installation.is_none() && has_first_file {
        return Err(Mistake::MissingInstallation.into());
    }
    let database = tables.finish().await?;
    Ok(Exported {
        database,
        installation,
    })
}

/// Why the reading of one manifest ends early.
pub(super) enum Stop {
    Mistake(Mistake),
    /// The other side has found a mistake, and tells it.
    NobodyWaits,
}

pub(super) fn read_all(
    source: &ExportSource,
    mut send: impl FnMut(Record) -> Result<(), Stop>,
    mut manifest: impl FnMut(&str) -> Result<(), Mistake>,
) -> Result<Option<Installation>, Error> {
    let (mut installation, mut parts) = (None, Vec::new());
    let mut has_documents = false;
    let mut summed = Summed::new(source.open(MAIN_MANIFEST)?.file);
    let main = BufReader::new(&mut summed);
    let result = record::read(main, |record| match record.model.as_str() {
        "depaper.installation" => {
            let own: Installation = own(
                &record,
                &["format", "version", "last_document_id", "scan_sources"],
            )?;
            if !(1..=FORMAT).contains(&own.format) {
                return Err(Stop::Mistake(Mistake::Format { found: own.format }));
            }
            let mut keys = std::collections::HashSet::new();
            if installation.is_some()
                || (own.format < 3 && (own.format == 1) != own.scan_sources.is_empty())
                || own
                    .scan_sources
                    .iter()
                    .any(|scan| !scan.valid() || !keys.insert(&scan.storage_id))
            {
                return Err(Stop::Mistake(Mistake::Own {
                    record: record.to_string(),
                }));
            }
            installation = Some(own);
            Ok(())
        }
        "depaper.documentmanifest" => {
            parts.push(own::<Part>(&record, &["file", "sha256"])?);
            Ok(())
        }
        _ => {
            has_documents |= record.model == "documents.document";
            send(record)
        }
    });
    if !finish(result, MAIN_MANIFEST)? {
        return Ok(None);
    }
    if let Some(own) = &mut installation
        && own.format == 3
    {
        own.manifest_sum = Some(summed.sum().map_err(|source| Error::Read {
            path: PathBuf::from(MAIN_MANIFEST),
            source,
        })?);
    }
    if installation.is_none() && !has_documents && parts.is_empty() {
        for name in separate(source)? {
            manifest(&name)?;
            let input = BufReader::new(source.open(&name)?.file);
            let result = record::read(input, |record| match record.model.as_str() {
                "documents.document"
                | "documents.note"
                | "documents.customfieldinstance"
                | "documents.documentbarcode" => send(record),
                _ => Err(Stop::Mistake(Mistake::Type {
                    record: record.to_string(),
                })),
            });
            if !finish(result, &name)? {
                return Ok(None);
            }
        }
    }
    for part in parts {
        manifest(&part.file)?;
        let mut input = Summed::new(source.open(&part.file)?.file);
        let result = record::read(&mut input, &mut send);
        if !finish(result, &part.file)? {
            return Ok(None);
        }
        let sum = input.sum().map_err(|source| Error::Read {
            path: PathBuf::from(&part.file),
            source,
        })?;
        if sum != part.sha256 {
            return Err(Mistake::Part { name: part.file }.into());
        }
    }
    Ok(installation)
}

/// Older split exports have no index. Only the two layouts used by the
/// exporter count. A complete main manifest takes precedence over stale files.
fn separate(source: &ExportSource) -> Result<Vec<String>, Error> {
    let mut names = Vec::new();
    for below in ["", "json"] {
        let path = source.root().join(below);
        let failed = |source| Error::Read {
            path: path.clone(),
            source,
        };
        let folder = match SourceFolder::open(source.root(), below.as_ref()) {
            Err(error) if below == "json" && error.kind() == std::io::ErrorKind::NotFound => {
                continue;
            }
            other => other.map_err(failed)?,
        };
        let mut bad = false;
        folder
            .each(|name, kind| {
                if !name.as_encoded_bytes().ends_with(b"-manifest.json") {
                    return;
                }
                if let (Ok(name), Entry::File) = (name.into_string(), kind) {
                    names.push(if below.is_empty() {
                        name
                    } else {
                        format!("{below}/{name}")
                    });
                } else {
                    bad = true;
                }
            })
            .map_err(failed)?;
        if bad {
            return Err(failed(std::io::ErrorKind::InvalidData.into()));
        }
    }
    names.sort_unstable();
    Ok(names)
}

/// Whether to go on after this manifest.
fn finish(result: Result<(), Failure<Stop>>, name: &str) -> Result<bool, Error> {
    match result {
        Ok(()) => Ok(true),
        Err(Failure::Stopped(Stop::NobodyWaits)) => Ok(false),
        Err(Failure::Stopped(Stop::Mistake(mistake))) => Err(mistake.into()),
        Err(Failure::Json(source)) => Err(Mistake::Json {
            name: super::layout::shown(name),
            line: source.line(),
            is_cut: source.is_eof(),
        }
        .into()),
    }
}

/// The fields of a record that only Depaper writes.
fn own<T: for<'de> Deserialize<'de>>(record: &Record, allowed: &[&str]) -> Result<T, Stop> {
    let unknown = record
        .fields
        .keys()
        .filter(|key| !allowed.contains(&key.as_str()));
    if let Some(key) = unknown
        .chain(record.files.keys())
        .chain(record.depaper.keys())
        .next()
    {
        return Err(Stop::Mistake(Mistake::Field {
            record: record.to_string(),
            field: super::layout::shown(key),
        }));
    }
    let fields = record.fields.iter();
    let fields =
        fields.map(|(name, json)| Some((name.clone(), serde_json::from_str(json.get()).ok()?)));
    let fields = fields.collect::<Option<serde_json::Map<_, _>>>();
    let value = fields.and_then(|fields| serde_json::from_value(fields.into()).ok());
    value.ok_or_else(|| {
        Stop::Mistake(Mistake::Own {
            record: record.to_string(),
        })
    })
}

/// Adds up everything that goes through.
struct Summed<R> {
    input: BufReader<R>,
    hash: Sha256,
}

impl<R: Read> Summed<R> {
    fn new(input: R) -> Self {
        Self {
            input: BufReader::new(input),
            hash: Sha256::new(),
        }
    }

    /// The checksum of the whole file, also of what nobody has read.
    fn sum(mut self) -> std::io::Result<String> {
        std::io::copy(&mut self, &mut std::io::sink())?;
        let sum = self.hash.finalize();
        Ok(sum.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

impl<R: Read> Read for Summed<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.input.read(buffer)?;
        self.hash.update(&buffer[..count]);
        Ok(count)
    }
}
