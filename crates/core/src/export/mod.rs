//! The export of an archive: all records as JSON, and all files. Administrators make it each
//! night, and it is their backup.
//!
//! `docs/export.md` has the format. This is the order of the steps:
//!
//! 1. A mark in the media folder: from now on, no file of a stored document goes.
//! 2. A look at the database that stays the same until its end. The lock of the media folder is
//!    there for this moment, so that no file is on its way to another name.
//! 3. The records go into a file, and the files to copy into a list. Nobody reads a stored file
//!    for this, so the look at the database does not last long.
//! 4. The files are copied. This can need hours, and everybody goes on with their work.
//! 5. Only when all of it is complete, the new files replace the old ones, the manifest last.

mod accounts;
mod documents;
mod files;
mod known;
mod labels;
mod list;
mod mail;
mod names;
mod protection;
mod record;
mod records;
mod workflows;
mod written;

use std::collections::{HashMap, HashSet};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use depaper_database::{DatabaseSettings, Record as FromDatabase, Snapshot};
use depaper_storage::{
    Cleaned, Error as StorageError, ExportFile, ExportFolder, Folder, LOCK_LIMIT, MediaStore,
};
use futures_util::TryStreamExt;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::import::blocking;
use crate::secret::{Place, Seal};
use crate::{Archive, Error};
use accounts::Numbers;
use files::{Copier, Damaged};
use known::{Known, is_manifest};
use list::{List, Reader};
use names::{BUNDLES, MAIN_MANIFEST, METADATA, Names};
use protection::{Protection, Target};
use record::{Manifest, OWN, Record, fields, write_json};
use written::{LastFiles, LastList, WRITTEN, Written};

/// The version of the format. A change that an old reader cannot understand needs a new one.
const FORMAT: i64 = 1;

/// What the user of the command has chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "they are the options of the command"
)]
pub struct ExportChoices {
    /// Compare the content of originals and archive files in the target with the checksums of
    /// the database, and not only the size and the time.
    pub compare_checksums: bool,
    /// Leave a JSON file as it is if its content is the same.
    pub compare_json: bool,
    /// Delete everything in the target that is not a part of the export.
    pub delete: bool,
    /// Use the paths of the media folder.
    pub use_filename_format: bool,
    pub no_archive: bool,
    pub no_thumbnail: bool,
    /// Use a folder for each kind of file.
    pub use_folder_prefix: bool,
    /// Write one manifest for each document.
    pub split_manifest: bool,
    /// Write only the records.
    pub data_only: bool,
    /// How many documents are in the memory at once.
    pub batch_size: u32,
    /// Protect exported secrets under a separate key.
    pub passphrase: Option<crate::Secret>,
}

impl Default for ExportChoices {
    fn default() -> Self {
        Self {
            compare_checksums: false,
            compare_json: false,
            delete: false,
            use_filename_format: false,
            no_archive: false,
            no_thumbnail: false,
            use_folder_prefix: false,
            split_manifest: false,
            data_only: false,
            batch_size: 500,
            passphrase: None,
        }
    }
}

use ExportChoices as Choices;

/// An export that somebody wants.
#[derive(Debug)]
pub struct Export {
    pub database: DatabaseSettings,
    pub media: MediaStore,
    /// An existing folder.
    pub target: PathBuf,
    pub choices: ExportChoices,
    /// The version of this program.
    pub version: &'static str,
}

/// What an export did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exported {
    pub documents: u64,
    pub copied: u64,
    /// Files that were in the target already.
    pub unchanged: u64,
    pub deleted: u64,
    /// Originals and archive files that are nowhere. With one of them, the target still has the
    /// last export, and not this one.
    pub missing: u64,
    /// How often the log names something that somebody has to look at, also a missing file.
    pub problems: u64,
}

/// A file that belongs to the export.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FileToCopy {
    /// The number of the document or of the version.
    document: Option<i64>,
    #[serde(with = "list::folder")]
    folder: Folder,
    /// Where it was at the time of the look. Nothing means that Depaper has lost the file.
    path: Option<String>,
    /// Its place in the export.
    name: String,
    /// SHA-256 of its content, if the database knows it.
    checksum: Option<String>,
    /// Whose file it is, see [`Known`].
    owner: String,
}

/// Reads the tables and writes the records.
struct Records<'a> {
    snapshot: Snapshot,
    out: Out<'a>,
}

/// Where the records go, and what is known while they are written.
struct Out<'a> {
    folder: &'a ExportFolder,
    remember: &'a mut dyn FnMut(&str) -> io::Result<()>,
    media: &'a MediaStore,
    manifest: Manifest<BufWriter<Target>>,
    list: List,
    choices: Choices,
    version: &'static str,
    names: Names,
    written: Written,
    format: i64,
    numbers: Numbers,
    seal: &'a Seal,
    /// The types of the custom fields.
    data_types: HashMap<i64, String>,
    documents: u64,
    /// Whether the export has a secret that somebody can read.
    has_secrets: bool,
    problems: u64,
}

impl Records<'_> {
    /// Gives each row of a query to a function.
    async fn each<T: FromDatabase + 'static>(
        &mut self,
        sql: &str,
        mut take: impl FnMut(&mut Out<'_>, T) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut rows = self.snapshot.rows::<T>(sql.into());
        while let Some(row) = rows.try_next().await? {
            take(&mut self.out, row)?;
        }
        Ok(())
    }

    /// The second value of each row by the first one. The lists keep the order of the query.
    async fn lists<T: 'static>(&mut self, sql: &str) -> Result<HashMap<i64, Vec<T>>, Error>
    where
        (i64, T): FromDatabase,
    {
        let mut lists: HashMap<_, Vec<_>> = HashMap::new();
        for (id, value) in self.snapshot.all::<(i64, T)>(sql.into()).await? {
            lists.entry(id).or_default().push(value);
        }
        Ok(lists)
    }

    /// All records, in the order of the contract.
    async fn write(&mut self, keeps_history: bool) -> Result<(), Error> {
        let sql = "SELECT id, data_type FROM depaper_custom_fields";
        let types: Vec<(i64, String)> = self.snapshot.all(sql.into()).await?;
        self.out.data_types = types.into_iter().collect();

        self.installation().await?;
        self.labels().await?;
        self.mail().await?;
        self.saved_views().await?;
        self.groups().await?;
        self.users().await?;
        self.preferences().await?;
        self.permissions().await?;
        self.grants().await?;
        self.workflows().await?;
        self.custom_fields().await?;
        let is_split = self.out.choices.split_manifest;
        if !is_split {
            self.field_values().await?;
        }
        self.ocr_templates().await?;
        if !is_split {
            self.barcodes().await?;
        }
        self.configuration().await?;
        if !is_split {
            self.notes().await?;
        }
        self.share_links().await?;
        self.social_accounts().await?;
        self.second_factors().await?;
        if keeps_history {
            self.history().await?;
        }
        self.documents().await?;
        self.bundles().await
    }
}

/// An error of the disk of the target, for example because it is full.
fn at_target(folder: &ExportFolder, error: io::Error) -> Error {
    folder.failed(error).into()
}

impl Out<'_> {
    fn add(&mut self, record: &Record) -> Result<(), Error> {
        let protected = match &self.manifest.writer().get_ref().protection {
            Some(key) => key.protected(record)?,
            None => None,
        };
        let added = self.manifest.add(protected.as_ref().unwrap_or(record));
        added.map_err(|error| at_target(self.folder, error))
    }

    fn copy(&mut self, file: FileToCopy) -> Result<(), Error> {
        self.names.keep(&file.name);
        let added = self.list.add(&file);
        added.map_err(|error| at_target(self.folder, error))
    }

    /// Writes the manifest of one document, and names it in the main one.
    fn add_apart(&mut self, name: &str, record: &Record, others: &[Record]) -> Result<(), Error> {
        let mut text = Vec::new();
        let written = (|| {
            let mut manifest = Manifest::new(&mut text)?;
            for record in [record].into_iter().chain(others) {
                manifest.add(record)?;
            }
            manifest.finish().map(drop)
        })();
        written.map_err(|error| at_target(self.folder, error))?;
        let (new, stored) = self.folder.write(&text)?;
        if !(self.choices.compare_json && self.folder.has_same(name, &new)?) {
            self.folder.place(new, name, false)?;
        }
        self.names.keep(name);
        let added = self.written.add(name, Some(&stored.sha256));
        added
            .and_then(|()| (self.remember)(name))
            .map_err(|error| at_target(self.folder, error))?;
        let fields = fields! { "file": name, "sha256": stored.sha256 };
        self.add(&Record::new("depaper.documentmanifest", record.id, fields))
    }

    /// A secret in clear text. If nobody can read it, the export goes on without it.
    fn secret(&mut self, stored: &str, place: &Place, what: &str) -> Option<String> {
        let opened = self.seal.open(stored, place).ok();
        self.opened(opened.is_some(), what);
        opened.map(|secret| secret.expose().to_owned())
    }

    fn opened(&mut self, is_whole: bool, what: &str) {
        self.has_secrets = true;
        if !is_whole {
            self.problems += 1;
            tracing::error!(
                "{what} is not in the export, because it was encrypted with another \
                 PAPERLESS_SECRET_KEY; set the right key, or enter it again"
            );
        }
    }

    fn has_file(&self, folder: Folder, path: &str) -> bool {
        self.media.identity(folder, path).is_some()
    }

    /// Something that can be missing without a loss of documents.
    fn tell_missing(&self, what: &str, folder: Folder, path: &str) {
        let place = self.media.folder(folder);
        // Whoever knows the name of a bundle can open its link.
        let (path, reason) = match folder {
            Folder::ShareLinkBundles => (place, "does not have it"),
            _ => (place.join(path), "is missing"),
        };
        tracing::warn!(
            "{what} is not in the export, because {} {reason}",
            crate::escaped(path.display())
        );
    }
}

impl Archive {
    /// Writes everything of an export that does not replace a part of the last one. The log
    /// names each problem. It is safe to drop this at any time: the last export is still there
    /// as it was. `show` hears how many files are done, and how many there are.
    pub async fn export(
        &self,
        export: Export,
        show: &dyn Fn(u64, u64),
    ) -> Result<PreparedExport, Error> {
        self.export_into(export, show, &mut |_| Ok(()), true).await
    }

    /// Like [Self::export], but also report the exact spelling of each file
    /// written to a fresh folder. Only use the list after successful publication.
    /// Reading the directory back can change case and Unicode normalization.
    /// Without a list of files, because the caller takes them out of the folder.
    pub async fn export_with_names(
        &self,
        export: Export,
        show: &dyn Fn(u64, u64),
        remember: &mut dyn FnMut(&str) -> io::Result<()>,
    ) -> Result<PreparedExport, Error> {
        self.export_into(export, show, remember, false).await
    }

    async fn export_into(
        &self,
        export: Export,
        show: &dyn Fn(u64, u64),
        remember: &mut dyn FnMut(&str) -> io::Result<()>,
        lists_files: bool,
    ) -> Result<PreparedExport, Error> {
        let Export {
            database,
            media,
            target,
            mut choices,
            version,
        } = export;
        let protection = choices
            .passphrase
            .take()
            .as_ref()
            .map(Protection::new)
            .transpose()?;
        let format = if protection.is_some() { 3 } else { FORMAT };
        let deletes = choices.delete;
        let folder = Arc::new(
            blocking(move || {
                let folder = prepare(&target, deletes)?;
                if format == 3 {
                    names::check_bundle_names(folder.path())
                        .map_err(|error| at_target(&folder, error))?;
                }
                Ok::<_, Error>(folder)
            })
            .await?,
        );
        let unfinished = Unfinished(Some(Arc::clone(&folder)));
        tell_leftovers(&folder);
        self.check_media(&media).await?;
        let mark = {
            let media = media.clone();
            blocking(move || media.begin_export()).await?
        };
        let snapshot = {
            let media = media.clone();
            let lock = blocking(move || media.lock(LOCK_LIMIT)).await?;
            let snapshot = Snapshot::open(&database).await?;
            drop(lock);
            snapshot
        };
        tracing::info!("the export has the state of this moment, and later changes are not in it");

        let (path, file) = folder.create()?;
        let (_, list) = folder.create()?;
        let written = Written::new(&folder, lists_files)?;
        let started = Manifest::new(BufWriter::new(Target { file, protection }));
        let mut records = Records {
            snapshot,
            out: Out {
                folder: &folder,
                remember,
                media: &media,
                manifest: started.map_err(|error| at_target(&folder, error))?,
                list: List::new(list),
                version,
                names: Names::new(folder.tells_apart()),
                written,
                numbers: Numbers::new(),
                format,
                seal: self.seal()?,
                data_types: HashMap::new(),
                documents: 0,
                has_secrets: false,
                problems: 0,
                choices: choices.clone(),
            },
        };
        records.write(self.keeps_history()).await?;
        // A long transaction would stand in the way of others.
        let Records { snapshot, out } = records;
        drop(snapshot);
        if format == 3 {
            tracing::warn!(
                "only secret fields are encrypted. Documents, text and password hashes are still readable"
            );
            if out.problems != 0 {
                return Err(at_target(
                    &folder,
                    io::Error::other("cannot read all secrets for the protected backup"),
                ));
            }
        } else if out.has_secrets {
            tracing::warn!(
                "the export has passwords and other secrets that everybody can read who gets its \
                 files; keep it in a safe place"
            );
        }
        let ended = out.manifest.finish();
        let ended = ended.and_then(|file| Ok(file.into_inner()?));
        let Target { file, protection } = ended.map_err(|error| at_target(&folder, error))?;
        let crypto = protection.map(Protection::finish).transpose()?;
        let list = out.list.read();
        let list = list.map_err(|error| at_target(&folder, error))?;
        let (documents, names, problems) = (out.documents, out.names, out.problems);
        let manifest = {
            let folder = Arc::clone(&folder);
            blocking(move || folder.seal(path, &file)).await?
        };

        if folder.is_mixed() {
            tracing::warn!(
                "the last export has stopped in its last step, so {} can have files of two \
                 exports; this one reads every file there, and repairs it",
                crate::escaped(folder.path().display())
            );
        }
        let last = {
            let folder = Arc::clone(&folder);
            blocking(move || Ok::<_, Error>(Last::read(&folder))).await?
        };
        let folder_of_copier = Arc::clone(&folder);
        let mut copier = Copier::new(self, &media, folder_of_copier, &choices, last, out.written);
        copier.copy(list, show, out.remember).await?;
        for name in [MAIN_MANIFEST, METADATA] {
            (out.remember)(name).map_err(|error| at_target(&folder, error))?;
        }
        let Copier {
            done,
            damaged,
            foreign,
            written,
            last,
            ..
        } = copier;
        drop(mark);
        unfinished.keep();
        Ok(PreparedExport {
            format: out.format,
            crypto,
            folder,
            choices,
            version,
            manifest,
            names,
            damaged,
            foreign,
            written,
            last: last.files,
            exported: Exported {
                documents,
                copied: done.copied,
                unchanged: done.unchanged,
                deleted: 0,
                missing: done.missing,
                problems: problems + done.problems,
            },
        })
    }
}

/// A signal drops the export while a thread copies a file for it, and the program does not wait
/// for this thread. So the folder would still be in use, and its copies would stay.
struct Unfinished(Option<Arc<ExportFolder>>);

impl Unfinished {
    fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(folder) = self.0.take() {
            folder.abandon();
        }
    }
}

/// An export with all of its files. The last one is still in the target.
pub struct PreparedExport {
    format: i64,
    crypto: Option<Value>,
    folder: Arc<ExportFolder>,
    choices: Choices,
    version: &'static str,
    manifest: ExportFile,
    names: Names,
    damaged: Vec<Damaged>,
    /// Files in the target whose name has another owner now, and nobody has the right file.
    foreign: Vec<String>,
    written: Written,
    last: LastFiles,
    exported: Exported,
}

impl PreparedExport {
    /// Replaces the last export, if this one is complete. Do not stop the program during this:
    /// it needs only a moment, and the target would have files of both.
    pub async fn publish(self) -> Result<Exported, Error> {
        let Self {
            folder,
            format,
            crypto,
            choices,
            version,
            manifest,
            names,
            damaged,
            foreign,
            written,
            last,
            mut exported,
        } = self;
        if exported.missing > 0 {
            let what = match exported.missing {
                1 => "1 file is missing".into(),
                count => format!("{count} files are missing"),
            };
            let last = match folder.is_export() {
                true => "keeps the last complete export, which can still have the file",
                false => "has no complete export",
            };
            tracing::error!(
                "the export is not complete, because {what}; for each one, bring the file back from \
                 an older backup, or delete the document; until then, {} {last}",
                crate::escaped(folder.path().display())
            );
            return Ok(exported);
        }
        let target = folder.path().to_owned();
        let (deletes, is_damaged) = (choices.delete, !damaged.is_empty());
        let mut metadata = json!({
            "version": version,
            OWN: {
                "format": format,
                "split_manifest": choices.split_manifest,
                "data_only": choices.data_only,
                "no_archive": choices.no_archive,
                "no_thumbnail": choices.no_thumbnail,
                "damaged": damaged,
            },
        });
        if let Some(settings) = crypto {
            metadata["__crypto__"] = settings;
        }
        let cleaned = blocking(move || {
            // The list still has the old files, so a stop before their deletion loses nothing.
            let (list, old) = written.finish(&folder, names, last, &foreign)?;
            let list = list.map(|(list, sha256)| {
                let (key, proof) = Written::proof(&sha256);
                metadata[OWN][key] = proof;
                (list, WRITTEN)
            });
            let mut text = Vec::new();
            let ended = write_json(&mut text, &metadata);
            ended.map_err(|error| at_target(&folder, error))?;
            text.push(b'\n');
            let (metadata, _) = folder.write(&text)?;
            let mut last = Vec::new();
            for (new, name) in list
                .into_iter()
                .chain([(metadata, METADATA), (manifest, MAIN_MANIFEST)])
            {
                if !(choices.compare_json && folder.has_same(name, &new)?) {
                    last.push((new, name));
                }
            }
            let mut moved = Vec::new();
            // The manifest names these files, and they are not from this export. So a restore
            // would show the page of another document, or give a wrong file to everybody with a
            // link.
            folder.publish_then(last, || {
                for name in foreign {
                    let new = folder.remove_old(&name, &old);
                    let new = new.map_err(|error| without_address(&folder, &name, error))?;
                    moved.extend(new.map(|new| (name, new)));
                }
                Ok(())
            })?;
            folder.forget_placed();
            // The only good copy of a damaged file can have an old name here.
            let cleaned = match choices.delete && !is_damaged {
                true => folder.delete_old(&old)?,
                false => Cleaned::default(),
            };
            Ok::<_, Error>((cleaned, moved))
        });
        let (cleaned, moved) = cleaned.await?;
        for (name, new) in moved {
            let (name, new) = match is_bundle(&name) {
                true => (
                    format!("a file in {BUNDLES}"),
                    "a name that begins with the old one".into(),
                ),
                false => (
                    crate::escaped(target.join(name).display()),
                    crate::escaped(new.display()),
                ),
            };
            tracing::warn!(
                "{name} is not the file of this export, and has changed or is not from an export, \
                 so it has a new name now: {new}"
            );
        }
        if deletes && is_damaged {
            tracing::warn!(
                "nothing was deleted in {}, because files of the archive are damaged, and an old \
                 file there can be the last good copy",
                crate::escaped(target.display())
            );
        }
        if cleaned.kept > 0 {
            // Whoever knows the name of a bundle can open its link.
            let examples = cleaned
                .examples
                .iter()
                .filter(|path| !path.starts_with(BUNDLES));
            let examples: Vec<_> = examples
                .map(|path| crate::escaped(path.display()))
                .collect();
            tracing::warn!(
                "{} files or links in {} stay, because they have changed, or nobody knows whether \
                 an export has written them{}{}; use a folder only for exports, and delete them \
                 yourself if you do not need them",
                cleaned.kept,
                crate::escaped(target.display()),
                if examples.is_empty() {
                    ""
                } else {
                    ", for example "
                },
                examples.join(", ")
            );
        }
        exported.deleted = cleaned.files;
        for disk in cleaned.other_disks {
            tracing::warn!(
                "{} is another disk, so nothing was deleted there",
                crate::escaped(disk.display())
            );
        }
        for problem in cleaned.problems {
            exported.problems += 1;
            let mut reason = crate::reasons(&problem);
            if reason.contains(&format!("{BUNDLES}/")) {
                reason = format!("a file in {BUNDLES}: {}", problem.without_path());
            }
            tracing::error!("cannot delete an old file: {reason}");
        }
        Ok(exported)
    }
}

/// Nobody can tell the unfinished files of a stopped export from files of the user, so they stay
/// until somebody looks at them.
pub fn tell_leftovers(folder: &ExportFolder) {
    if let Some((work, count)) = folder.leftovers() {
        tracing::warn!(
            "{} has {count} files or folders from before this export, for example of an export \
             that was killed; they are in no export and nothing removes them, so look at them, \
             and delete what you do not need, but keep the files lock, mixed, placed, \
             empty-start and other-start",
            crate::escaped(work.display())
        );
    }
}

/// Whoever knows the name of a bundle can open its link. So it must not be in the log.
fn is_bundle(name: &str) -> bool {
    Path::new(name).starts_with(BUNDLES)
}

fn without_address(folder: &ExportFolder, name: &str, error: StorageError) -> StorageError {
    match is_bundle(name) {
        true => StorageError::Io {
            path: folder.path().join(BUNDLES),
            source: io::Error::other(error.without_path()),
        },
        false => error,
    }
}

/// Opens the target, and refuses a deletion in a folder that is not for exports.
fn prepare(target: &Path, deletes: bool) -> Result<ExportFolder, Error> {
    let has_export = |folder: &Path| {
        let has = |name: &str| folder.join(name).is_file();
        // An old release has another name for the metadata.
        (has(METADATA) || has("version.json")) && is_manifest(&folder.join(MAIN_MANIFEST))
    };
    let folder = ExportFolder::open(target)?;
    let first = if has_export(folder.path()) {
        folder.mark_as_export();
        None
    } else {
        let other = folder.others()?;
        if deletes
            && !folder.began_empty()
            && let Some(other) = other
        {
            if !folder.unfinished_folder() {
                folder.mark_as_export();
            }
            return Err(Error::NotAnExport {
                target: folder.path().into(),
                other,
            });
        }
        Some(other.is_none())
    };
    if deletes {
        folder.refuse_archive()?;
    }
    if let Some(empty) = first {
        folder.begin_folder(empty)?;
    }
    Ok(folder)
}

/// What the last export says. Without readable files, it is nothing.
struct Last {
    /// The files that were damaged, by the number of the document and the kind.
    damaged: HashSet<(i64, String)>,
    known: Known,
    files: LastFiles,
}

impl Last {
    fn read(folder: &ExportFolder) -> Self {
        let text = std::fs::read(folder.path().join(METADATA)).unwrap_or_default();
        let last: Value = serde_json::from_slice(&text).unwrap_or_default();
        let damaged = Vec::<Damaged>::deserialize(&last[OWN]["damaged"]);
        let damaged = damaged.unwrap_or_default().into_iter();
        Self {
            damaged: damaged.map(|file| (file.document, file.file)).collect(),
            known: Known::read(folder, &last),
            files: LastFiles {
                list: LastList::read(folder, &last),
                metadata: last,
            },
        }
    }
}
