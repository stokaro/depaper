//! The names of the files of a document in the media folder. The crate
//! `depaper-file-names` has the language of the templates and the rules for
//! names. Here is what needs the database and the folder: the data of a
//! document, the template that counts, and a name that nothing else has.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, folded_path};
use depaper_file_names::{
    self as file_names, CustomField, DocumentPlaceholders, Label, Placeholders, Refusal, Runner,
    check_length,
};
use depaper_storage::{Error as StorageError, Folder, MediaLock, default_name, extension};
use jiff::{Timestamp, civil, tz::TimeZone};

use super::creation::{NewDocument, inbox_tags_for, read_values};
use super::custom_field::{Definition, read_fields};
use super::holders::{Holder, Question};
use super::parts::{CustomValue, texts};
use super::{Document, DocumentDetails, Text};
use crate::access::unknown;
use crate::import::{blocking, stem};
use crate::object::{one, visible};
use crate::tree::Tree;
use crate::workflow::run::Subject;
use crate::{
    Action, Actor, Archive, Date, Error, FilePlace, Found, Imports, Kind, Problems, Reading, Right,
    SharingDetails, moves, now, reasons,
};

/// The rules of an installation for the names of files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileNames {
    /// The template for documents without a storage path. Without it, they have
    /// their default names.
    pub template: Option<String>,
    /// Whether a value that a document does not have disappears from the name.
    /// Otherwise its place has the word `none`.
    pub removes_missing: bool,
}

/// What gives the files of a version their names.
#[derive(Clone, Debug)]
pub(crate) struct Naming {
    /// The template that counts, if there is one.
    template: Option<String>,
    removes_missing: bool,
    values: file_names::Document,
    /// The number behind the name, for every file but the first one.
    version: Option<i32>,
}

/// The records that a document names by their numbers.
struct Related {
    owner: Option<i64>,
    correspondent: Option<i64>,
    document_type: Option<i64>,
    storage_path: Option<i64>,
    tags: Vec<i64>,
    custom_fields: Vec<(i64, Option<CustomValue>)>,
}

impl Naming {
    /// For the first file of a document that is not in the database yet. Its
    /// number is not known yet either, see [`Naming::with_id`].
    pub async fn of_new(
        connection: &mut Connection,
        rules: &FileNames,
        time_zone: &TimeZone,
        new: &NewDocument,
        owner: Option<i64>,
    ) -> Result<Self, Error> {
        let mut tags = new.tags.clone();
        if !new.has_inbox_tags {
            tags.extend(inbox_tags_for(connection, owner).await?);
        }
        let tree = Actor::system().visible(Kind::Tag);
        let tree = Tree::read(connection, tree, Kind::Tag).await?;
        let above: Vec<_> = tags.iter().flat_map(|tag| tree.ancestors(*tag)).collect();
        tags.extend(above);
        tags.sort_unstable();
        tags.dedup();
        let ids: Vec<_> = new.custom_fields.iter().map(|(id, _)| *id).collect();
        let fields = read_fields(connection, &ids).await?;
        let related = Related {
            owner,
            correspondent: new.correspondent_id,
            document_type: new.document_type_id,
            storage_path: new.storage_path_id,
            tags,
            custom_fields: read_values(connection, &new.custom_fields).await?,
        };
        let file = &new.file;
        let time = moment(now());
        let values = file_names::Document {
            id: new.id,
            title: new.title.clone(),
            content: None,
            page_count: file.page_count.map(Into::into),
            created: day(new.created),
            added: time,
            modified: time,
            archive_serial_number: new.archive_serial_number,
            mime_type: file.mime_type.clone(),
            checksum: file.checksum.clone(),
            archive_checksum: file.archive.as_ref().map(|copy| copy.checksum.clone()),
            filename: None,
            archive_filename: None,
            original_filename: Some(file.original_name.clone()),
            owner: None,
            correspondent: None,
            document_type: None,
            storage_path: None,
            tags: Vec::new(),
            custom_fields: Vec::new(),
            added_on: time_zone.to_datetime(time).date(),
        };
        let values = with_names(connection, &Actor::system(), values, related, &fields).await?;
        let path = values.storage_path.as_ref().map(|(_, path)| path);
        let mut naming = Self {
            template: path.or(rules.template.as_ref()).cloned(),
            removes_missing: rules.removes_missing,
            values,
            version: None,
        };
        if naming.needs_content() {
            naming.values.content = Some(file.text.clone());
        }
        Ok(naming)
    }

    /// For the next version of a document. It has the name of the document with
    /// a number behind it.
    pub async fn of_version(
        archive: &Archive,
        rules: &FileNames,
        time_zone: &TimeZone,
        document: i64,
    ) -> Result<Self, Error> {
        let actor = Actor::system();
        let template = Template::OfDocument(rules.template.as_deref());
        let (template, values) = data(archive, &actor, time_zone, document, template).await?;
        let mut connection = archive.database().connection().await?;
        let last = Query::select()
            .column(Alias::new("last_version_number"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("id")).eq(document))
            .take();
        let last: Option<(i32,)> = connection.fetch_optional(&last).await?;
        let (last,) = last.ok_or(Error::NotFound)?;
        Ok(Self {
            template,
            removes_missing: rules.removes_missing,
            values,
            version: Some(last + 1),
        })
    }

    /// For the files that a document has already.
    pub async fn of_stored(
        archive: &Archive,
        rules: &FileNames,
        time_zone: &TimeZone,
        document: i64,
    ) -> Result<Self, Error> {
        let actor = Actor::system();
        let template = Template::OfDocument(rules.template.as_deref());
        let (template, values) = data(archive, &actor, time_zone, document, template).await?;
        Ok(Self {
            template,
            removes_missing: rules.removes_missing,
            values,
            version: None,
        })
    }

    /// The names of all versions follow from the one of the document, or from
    /// its number if the template does not give one.
    pub fn of_number(&self, wanted: Option<&str>, version: i32) -> String {
        let suffix = suffix(Some(version).filter(|number| *number > 0));
        match wanted {
            Some(name) => format!("{name}{suffix}"),
            None => default_name(self.values.id, &suffix),
        }
    }

    fn needs_content(&self) -> bool {
        let template = self.template.as_deref();
        template.is_some_and(file_names::needs_content)
    }

    pub fn with_id(mut self, id: i64) -> Self {
        self.values.id = id;
        self
    }

    /// The version that this is for, unless it is the first file.
    pub fn version(&self) -> Option<i32> {
        self.version
    }

    /// The name that the template gives, without an extension. Nothing means
    /// that there is no template. It blocks the thread, for up to some seconds
    /// if the template is a bad one.
    pub fn wanted(&self, runner: &mut Runner) -> Result<Option<String>, file_names::Error> {
        let Some(template) = &self.template else {
            return Ok(None);
        };
        let name = runner.name(template, &self.values, self.removes_missing)?;
        Ok(Some(name + &suffix(self.version)))
    }

    /// The name without a template, also without an extension.
    pub fn default(&self) -> String {
        default_name(self.values.id, &suffix(self.version))
    }
}

/// What comes behind the name of a version that is not the first file.
fn suffix(version: Option<i32>) -> String {
    // The first file counts as the version 1 there.
    let version = version.map(|number| format!("_v{}", number + 1));
    version.unwrap_or_default()
}

/// Which template counts for a document.
#[derive(Clone, Copy)]
enum Template<'a> {
    /// The one of its storage path, or this one.
    OfDocument(Option<&'a str>),
    This(&'a str),
}

/// The template that counts, and the data of a document for it, as far as the
/// reader can see them. What is hidden from them counts as missing.
async fn data(
    archive: &Archive,
    reader: &Actor,
    time_zone: &TimeZone,
    id: i64,
    template: Template<'_>,
) -> Result<(Option<String>, file_names::Document), Error> {
    let stored = archive.stored_version(reader, id, Some(id)).await?;
    let mut connection = archive.database().connection().await?;
    let reading = Reading {
        actor: reader,
        order: &[],
        sharing: SharingDetails::default(),
        details: DocumentDetails {
            version: Some(id),
            ..Default::default()
        },
    };
    let found: Found<Document> =
        one(&mut connection, &reading, id, visible::<Document>(reader)).await?;
    let document = found.object;
    let file = document.first_file().ok_or(Error::NotFound)?;
    let ids = document.custom_fields.iter().map(|field| field.field_id);
    let fields = read_fields(&mut connection, &ids.collect::<Vec<_>>()).await?;
    let custom_fields = document.custom_fields.iter();
    let related = Related {
        owner: found.sharing.and_then(|sharing| sharing.owner),
        correspondent: document.correspondent_id,
        document_type: document.document_type_id,
        storage_path: document.storage_path_id,
        tags: document.tags.clone(),
        custom_fields: custom_fields
            .map(|field| (field.field_id, field.value.clone()))
            .collect(),
    };
    // The server itself has no number.
    let has_shown_name = reader.user_id().is_none() || !stored.has_hidden_name();
    let values = file_names::Document {
        id,
        title: document.title.clone(),
        content: None,
        page_count: file.page_count.map(Into::into),
        created: day(document.created),
        added: moment(document.added_at),
        modified: moment(document.modified_at),
        archive_serial_number: document.archive_serial_number,
        mime_type: file.mime_type.clone(),
        checksum: file.checksum.clone(),
        archive_checksum: stored.archive_checksum.clone(),
        filename: has_shown_name.then(|| stored.original_name()),
        archive_filename: file.archive_path.clone().filter(|_| has_shown_name),
        original_filename: file.original_name.clone(),
        owner: None,
        correspondent: None,
        document_type: None,
        storage_path: None,
        tags: Vec::new(),
        custom_fields: Vec::new(),
        added_on: time_zone.to_datetime(moment(document.added_at)).date(),
    };
    let mut values = with_names(&mut connection, reader, values, related, &fields).await?;
    let template = match template {
        Template::This(template) => Some(template.to_owned()),
        Template::OfDocument(other) => {
            let path = values.storage_path.as_ref().map(|(_, path)| path.as_str());
            path.or(other).map(Into::into)
        }
    };
    if template.as_deref().is_some_and(file_names::needs_content) {
        let mut text = texts(&mut connection, Text::All, &[id]).await?;
        values.content = Some(text.remove(&id).unwrap_or_default());
    }
    Ok((template, values))
}

/// Adds the records that the reader can see.
async fn with_names(
    connection: &mut Connection,
    reader: &Actor,
    values: file_names::Document,
    related: Related,
    fields: &BTreeMap<i64, Definition>,
) -> Result<file_names::Document, Error> {
    let names = seen(connection, reader, related, fields).await?;
    Ok(file_names::Document {
        owner: names.owner,
        correspondent: names.correspondent,
        document_type: names.document_type,
        storage_path: names.storage_path,
        tags: names.tags,
        custom_fields: names.custom_fields,
        ..values
    })
}

/// The records of [`Related`] that the reader can see, with their names.
#[derive(Default)]
struct Seen {
    owner: Option<Label>,
    correspondent: Option<Label>,
    document_type: Option<Label>,
    storage_path: Option<(Label, String)>,
    tags: Vec<Label>,
    custom_fields: Vec<CustomField>,
}

/// What a template of a workflow can know about a document beside its [`Subject`].
pub(crate) struct About<'a> {
    /// The name that the file had when it came.
    pub name: &'a str,
    pub added_at: i64,
    /// Nobody knows them at the start of an import.
    pub created_and_id: Option<(Date, i64)>,
    /// The present name of the original in the media folder. A new document has none yet.
    pub stored_name: Option<String>,
}

/// What the templates of workflows see of a document.
pub(crate) async fn placeholders(
    connection: &mut Connection,
    time_zone: &TimeZone,
    subject: &Subject,
    about: &About<'_>,
) -> Result<Placeholders, Error> {
    let About {
        name: file_name,
        added_at,
        created_and_id,
        ref stored_name,
    } = *about;
    let ids: Vec<_> = subject.fields.iter().map(|(id, _)| *id).collect();
    let fields = read_fields(connection, &ids).await?;
    let related = Related {
        owner: subject.owner,
        correspondent: subject.correspondent,
        document_type: subject.document_type,
        storage_path: None,
        tags: Vec::new(),
        custom_fields: subject.fields.clone(),
    };
    let names = seen(connection, &Actor::system(), related, &fields).await?;
    let name = |label: Option<Label>| label.map(|label| label.name).unwrap_or_default();
    let added = moment(added_at);
    let stem = stem(file_name);
    Ok(Placeholders {
        correspondent: name(names.correspondent),
        document_type: name(names.document_type),
        owner_username: name(names.owner),
        added: time_zone.to_datetime(added),
        added_offset: time_zone.to_offset(added).seconds(),
        created: created_and_id.map(|(created, _)| day(created)),
        original_filename: stem.into(),
        // At the start of an import, the file has no other name.
        filename: match (created_and_id, stored_name) {
            (None, _) => stem.into(),
            (Some(_), None) => String::new(),
            (Some(_), Some(path)) => {
                let name = path.rsplit('/').next().unwrap_or_default();
                name.rsplit_once('.').map_or(name, |(stem, _)| stem).into()
            }
        },
        custom_fields: names.custom_fields,
        // The title and the address are empty here, as in v3.6.3.
        document: created_and_id.map(|(_, id)| DocumentPlaceholders {
            id: id.to_string(),
            ..DocumentPlaceholders::default()
        }),
    })
}

async fn seen(
    connection: &mut Connection,
    reader: &Actor,
    related: Related,
    fields: &BTreeMap<i64, Definition>,
) -> Result<Seen, Error> {
    let mut values = Seen::default();
    let first = |labels: Vec<Label>| labels.into_iter().next();
    let ids = related.correspondent;
    values.correspondent = first(labels(connection, reader, Kind::Correspondent, ids).await?);
    let ids = related.document_type;
    values.document_type = first(labels(connection, reader, Kind::DocumentType, ids).await?);
    values.tags = labels(connection, reader, Kind::Tag, related.tags).await?;
    if let Some(id) = related.storage_path {
        let path = reader
            .visible(Kind::StoragePath)
            .exprs(["name", "path"].map(|name| Kind::StoragePath.column(name)))
            .and_where(Kind::StoragePath.column("id").eq(id))
            .take();
        let path: Option<(String, String)> = connection.fetch_optional(&path).await?;
        values.storage_path = path.map(|(name, path)| (Label { id, name }, path));
    }
    let sees_users =
        |id: &i64| reader.may(Right::To(Action::View, Kind::User)) || reader.user_id() == Some(*id);
    if let Some(id) = related.owner.filter(sees_users) {
        let name = Query::select()
            .column(Alias::new("username"))
            .from(Alias::new(Kind::User.place().table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        let name: Option<(String,)> = connection.fetch_optional(&name).await?;
        values.owner = name.map(|(name,)| Label { id, name });
    }
    // A user without this right sees the numbers of the fields, and no names.
    let sees_fields = reader.may(Right::To(Action::View, Kind::CustomField));
    let custom_fields = related.custom_fields.into_iter().filter(|_| sees_fields);
    let custom_fields = custom_fields.filter_map(|(id, value)| {
        let field = fields.get(&id)?;
        Some(CustomField {
            name: field.name.clone(),
            kind: field.kind().into(),
            value: value.map(|value| in_template(field, value)),
        })
    });
    values.custom_fields = custom_fields.collect();
    Ok(values)
}

/// The names of these records that the reader can see.
async fn labels(
    connection: &mut Connection,
    reader: &Actor,
    kind: Kind,
    ids: impl IntoIterator<Item = i64>,
) -> Result<Vec<Label>, Error> {
    let ids: Vec<_> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let these = connection.system().id_in_set(kind.column("id"), &ids);
    let names = reader
        .visible(kind)
        .exprs(["id", "name"].map(|name| kind.column(name)))
        .and_where(these)
        .take();
    let names: Vec<(i64, String)> = connection.fetch_all(&names).await?;
    let names = names.into_iter().map(|(id, name)| Label { id, name });
    Ok(names.collect())
}

/// A choice has its name in a template, and not its ID.
fn in_template(field: &Definition, value: CustomValue) -> file_names::CustomValue {
    match value {
        CustomValue::Text(text) => {
            let name = field.choice(&text).map(Into::into);
            file_names::CustomValue::Text(name.unwrap_or(text))
        }
        CustomValue::Date(date) => file_names::CustomValue::Date(day(date)),
        CustomValue::Boolean(value) => file_names::CustomValue::Boolean(value),
        CustomValue::Integer(number) => file_names::CustomValue::Integer(number),
        CustomValue::Number(number) => file_names::CustomValue::Float(number),
        CustomValue::Documents(ids) => file_names::CustomValue::Documents(ids),
    }
}

fn day(date: Date) -> civil::Date {
    let day = i16::try_from(date.year()).ok().and_then(|year| {
        civil::Date::new(
            year,
            u8::from(date.month()).cast_signed(),
            date.day().cast_signed(),
        )
        .ok()
    });
    day.unwrap_or_default()
}

/// A time in microseconds since 1970.
fn moment(time: i64) -> Timestamp {
    Timestamp::from_microsecond(time).unwrap_or_default()
}

/// Why the files cannot have a name.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoName {
    #[error(transparent)]
    Name(#[from] Refusal),
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// Nobody could look into the folder. The second value is there if the disk
    /// is the reason, and not this name.
    #[error("{0}")]
    Folder(String, Option<StorageError>),
    #[error("cannot ask the old database for its files: {0}")]
    OldFiles(String),
}

/// The names of an original and of its archive file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    pub original: String,
    pub archive: Option<String>,
}

/// The names in one folder that differ only in their number.
struct Series<'a> {
    folder: Folder,
    extension: &'a str,
    /// The next number to try.
    next: u32,
    found: Option<String>,
}

impl Question<'_> {
    /// Looks for names that are free on the disk and that nothing knows, see
    /// [`holders`](super::holders): the base with the extension, and then with
    /// `_01`, `_02` and so on. The archive file has a number of its own.
    pub async fn free_names(
        &self,
        database: &Database,
        base: &str,
        extension: &str,
        has_archive: bool,
    ) -> Result<Result<Names, NoName>, Error> {
        let mut series = vec![(Folder::Originals, extension)];
        series.extend(has_archive.then_some((Folder::ArchiveFiles, ".pdf")));
        let names = self.free_in(database, base, &series).await?;
        Ok(names.map(|names| {
            let mut names = names.into_iter();
            Names {
                original: names.next().unwrap_or_default(),
                archive: names.next(),
            }
        }))
    }

    /// The same for a new archive file of a version whose original is there.
    pub async fn free_archive_name(
        &self,
        database: &Database,
        base: &str,
    ) -> Result<Result<String, NoName>, Error> {
        let series = [(Folder::ArchiveFiles, ".pdf")];
        let names = self.free_in(database, base, &series).await?;
        Ok(names.map(|mut names| names.pop().unwrap_or_default()))
    }

    /// One name for each of these folders, with the extension there.
    async fn free_in(
        &self,
        database: &Database,
        base: &str,
        series: &[(Folder, &str)],
    ) -> Result<Result<Vec<String>, NoName>, Error> {
        let mut series: Vec<_> = series
            .iter()
            .map(|&(folder, extension)| Series {
                folder,
                extension,
                next: 0,
                found: None,
            })
            .collect();
        for series in &series {
            if let Err(refusal) = check_length(&format!("{base}{}", series.extension)) {
                return Ok(Err(refusal.into()));
            }
        }
        let mut count = 1;
        while series.iter().any(|series| series.found.is_none()) {
            let open = series.iter().filter(|series| series.found.is_none());
            let open: Vec<_> = open
                .map(|series| (series.folder, series.extension.to_owned(), series.next))
                .collect();
            let (lock, base) = (Arc::clone(self.lock), base.to_owned());
            let free = blocking(move || {
                let free = open.into_iter().map(|(folder, extension, next)| {
                    let names = lock.free_names(folder, &base, &extension, next, count)?;
                    Ok::<_, StorageError>(names.into_iter().map(move |name| (folder, name)))
                });
                let free = free.collect::<Result<Vec<_>, _>>()?;
                Ok::<Vec<_>, StorageError>(free.into_iter().flatten().collect())
            });
            let free = match free.await {
                Ok(free) => free,
                Err(error) => return Ok(Err(error.into())),
            };
            let places = free
                .iter()
                .map(|(folder, (_, name))| (*folder, name.clone()));
            let taken = match self.holders(database, &places.collect::<Vec<_>>()).await {
                Ok(holders) => holders,
                Err(Error::OldFilesUnknown(reason)) => return Ok(Err(NoName::OldFiles(reason))),
                Err(error) => return Err(error),
            };
            let taken: HashSet<_> = taken.into_iter().map(|(_, place)| place).collect();
            for (folder, (number, name)) in free {
                let series = series.iter_mut().find(|series| series.folder == folder);
                let Some(series) = series.filter(|series| series.found.is_none()) else {
                    continue;
                };
                series.next = number + 1;
                let place = (folder, name);
                if !taken.contains(&place) {
                    series.found = Some(place.1);
                }
            }
            count = (count * 4).min(1000);
        }
        let names: Vec<_> = series
            .into_iter()
            .filter_map(|series| series.found)
            .collect();
        for name in &names {
            if let Err(refusal) = check_length(name) {
                return Ok(Err(refusal.into()));
            }
        }
        Ok(Ok(names))
    }
}

/// A stored file that perhaps gets another name.
#[derive(Clone, Debug)]
pub(crate) struct NamedFile {
    /// The version that has the file.
    pub version: i64,
    pub folder: Folder,
    /// The name that it has now.
    pub path: String,
    /// The name that it should have, without an extension.
    pub base: String,
    pub extension: String,
}

/// The answer for one file.
#[derive(Debug)]
pub(crate) enum NewName {
    /// It has the best name already.
    Same,
    Free(String),
    /// Another file gets a name now that differs from the next one only in its
    /// spelling, such as `Rent` and `rent`. Only the folder can say whether both
    /// can be there, and only when it has the first one.
    Later,
    None(NoName),
}

/// The name in the series `base`, `base_01`, `base_02` and so on.
fn numbered(base: &str, number: u32, extension: &str) -> String {
    match number {
        0 => format!("{base}{extension}"),
        _ => format!("{base}_{number:02}{extension}"),
    }
}

/// The number of a name in the series `base`, `base_01`, `base_02` and so on.
pub(crate) fn number_in_series(path: &str, base: &str, extension: &str) -> Option<u32> {
    let rest = path.strip_prefix(base)?.strip_suffix(extension)?;
    if rest.is_empty() {
        return Some(0);
    }
    let number = rest.strip_prefix('_')?.parse().ok()?;
    (number > 0 && rest == format!("_{number:02}")).then_some(number)
}

impl NamedFile {
    pub fn has_plain_name(&self) -> bool {
        self.number() == Some(0)
    }

    pub fn plain_name(&self) -> String {
        numbered(&self.base, 0, &self.extension)
    }

    /// The number of its present name in the series. The first name has 0.
    pub fn number(&self) -> Option<u32> {
        number_in_series(&self.path, &self.base, &self.extension)
    }

    /// The number after this answer.
    pub fn number_after(&self, new: &NewName) -> Option<u32> {
        match new {
            NewName::Free(name) => number_in_series(name, &self.base, &self.extension),
            NewName::Same | NewName::Later | NewName::None(_) => self.number(),
        }
    }

    /// The series and the number of a free name that this file got.
    pub fn in_series(&self, new: &NewName) -> Option<(SeriesKey, u32)> {
        let NewName::Free(name) = new else {
            return None;
        };
        let number = number_in_series(name, &self.base, &self.extension)?;
        let series = (self.folder, self.base.clone(), self.extension.clone());
        Some((series, number))
    }

    /// The number and the name in the series if the present name differs from it
    /// only in its spelling, and the folder takes both for one. Then the folder
    /// says that the new name is taken, by this very file.
    fn other_spelling(&self, lock: &MediaLock) -> Option<(u32, String)> {
        if self.number().is_some() {
            return None;
        }
        let number = number_in_series(
            &folded_path(&self.path),
            &folded_path(&self.base),
            &folded_path(&self.extension),
        )?;
        let name = numbered(&self.base, number, &self.extension);
        self.can_be_spelled(lock, &name).then_some((number, name))
    }

    /// Whether the folder has nothing but this file under another spelling of
    /// its name.
    fn can_be_spelled(&self, lock: &MediaLock, name: &str) -> bool {
        let media = lock.media();
        let folder = |path: &str| path.rfind('/').map(|end| path[..end].to_owned());
        match media.open_file(self.folder, name) {
            Ok(_) => {
                let one = media.identity(self.folder, name);
                one.is_some()
                    && one == media.identity(self.folder, &self.path)
                    && !lock
                        .tells_apart(self.folder, name, &self.path)
                        .unwrap_or(true)
            }
            Err(StorageError::OtherUnicodeForm { .. }) => folder(name) == folder(&self.path),
            Err(_) => false,
        }
    }
}

/// A file of a series that has no answer yet: its index, and the number that a
/// new one must be lower than.
type Open = (usize, u32);

/// All names that differ only in their number: the folder, the name without a
/// number, and the extension.
pub(crate) type SeriesKey = (Folder, String, String);

/// The first number of each series that is perhaps free. Every lower one was
/// taken when somebody looked, or belongs to a file that got it here. A caller
/// with many files keeps this for all of them: thousands of files can differ only
/// in their number. If a file does not get its number after all, use
/// [`give_back`].
pub(crate) type Taken = HashMap<SeriesKey, u32>;

/// This number is perhaps free again.
pub(crate) fn give_back(taken: &mut Taken, (series, number): (SeriesKey, u32)) {
    if let Some(next) = taken.get_mut(&series) {
        *next = Ord::min(number, *next);
    }
}

/// The names that the files of one turn get, each under its folded form.
type Given = HashMap<FilePlace, String>;

impl Question<'_> {
    /// Looks for better names for all of these files at once: free on the disk,
    /// and known to nobody but the file itself. No two of them get the same one,
    /// or two that a disk can take for one.
    /// The second value says who knows the places in `also`, so that nobody has
    /// to ask twice.
    pub async fn better_names(
        &self,
        database: &Database,
        files: Vec<NamedFile>,
        also: Vec<FilePlace>,
        taken: &mut Taken,
    ) -> Result<(Vec<NewName>, Vec<(Holder, FilePlace)>), Error> {
        let files = Arc::new(files);
        let (lock, these) = (Arc::clone(self.lock), Arc::clone(&files));
        let spelled = blocking(move || {
            let spelled = these.iter().map(|file| file.other_spelling(&lock));
            spelled.collect::<Vec<_>>()
        });
        let mut spelled = spelled.await;
        let names = files.iter().zip(&spelled);
        let mut places: Vec<_> = names
            .filter_map(|(file, spelled)| Some((file.folder, spelled.as_ref()?.1.clone())))
            .collect();
        places.extend(also);
        // With a mark for each of 100,000 documents, this question reads them all.
        // So it is there once, and not for each series.
        let moves = moves::noted_places(&mut database.connection().await?).await?;
        let holders = self.holders_beside(database, &places, Some(&moves)).await?;
        let holders = holders
            .into_iter()
            .map(|(holder, place, _)| (holder, place));
        let holders: Vec<_> = holders.collect();
        let is_of_others = |file: &NamedFile, holders: &[(Holder, FilePlace)], name: &str| {
            holders.iter().any(|(holder, (folder, held))| {
                *folder == file.folder && held == name && *holder != Holder::Version(file.version)
            })
        };
        for (file, name) in files.iter().zip(&mut spelled) {
            name.take_if(|(_, name)| is_of_others(file, &holders, name));
        }

        let mut answers: Vec<Option<NewName>> = Vec::with_capacity(files.len());
        let mut series: BTreeMap<_, Vec<Open>> = BTreeMap::new();
        for (index, file) in files.iter().enumerate() {
            let spelled = spelled[index].as_ref().map(|(number, _)| *number);
            let limit = file.number().or(spelled).unwrap_or(u32::MAX);
            answers.push(match check_length(&file.plain_name()) {
                _ if file.has_plain_name() => Some(NewName::Same),
                Err(refusal) => Some(NewName::None(refusal.into())),
                Ok(()) => None,
            });
            if answers[index].is_none() {
                let is_archive = file.folder == Folder::ArchiveFiles;
                let key = (&*file.base, &*file.extension, is_archive);
                series.entry(key).or_default().push((index, limit));
            }
        }
        // `Rent_01` can be the second file with the name `Rent`, or the first one
        // with the name `Rent_01`. So all series share one list.
        let mut given = Given::new();
        for open in series.into_values() {
            let answers = (&mut *answers, &mut given);
            self.number_series((database, &moves), &files, open, taken, answers)
                .await?;
        }
        let answers = answers.into_iter().zip(spelled);
        let answers = answers.map(|(answer, spelled)| match (answer, spelled) {
            (None, Some((_, name))) => NewName::Free(name),
            (answer, _) => answer.unwrap_or(NewName::Same),
        });
        Ok((answers.collect(), holders))
    }

    /// Gives the files of one series the free numbers. A file without an answer
    /// has no better name. The names in `given` belong to other files, and the
    /// folder does not have them yet.
    async fn number_series(
        &self,
        (database, moves): (&Database, &[(i64, FilePlace)]),
        files: &[NamedFile],
        mut open: Vec<Open>,
        taken: &mut Taken,
        (answers, given): (&mut [Option<NewName>], &mut Given),
    ) -> Result<(), Error> {
        let Some(NamedFile {
            folder,
            base,
            extension,
            ..
        }) = open.first().map(|(index, _)| &files[*index])
        else {
            return Ok(());
        };
        let folder = *folder;
        // The last one fills a gap. Otherwise its neighbor does, and leaves the
        // next gap, until every file has moved.
        open.sort_by_key(|(_, limit)| Reverse(*limit));
        let key = (folder, base.clone(), extension.clone());
        let next = taken.entry(key).or_default();
        let mut count = open.len();
        loop {
            open.retain(|(_, limit)| *limit > *next);
            if open.is_empty() {
                return Ok(());
            }
            let (lock, from) = (Arc::clone(self.lock), *next);
            let (base, extension) = (base.clone(), extension.clone());
            let free =
                blocking(move || lock.free_names(folder, &base, &extension, from, count)).await;
            let free = match free {
                Ok(free) => free,
                Err(error) => {
                    // Each file gets the reason, and an error has no copy.
                    let reason = reasons(&error);
                    for (index, _) in open {
                        let reason = NoName::Folder(reason.clone(), error.of_the_disk());
                        answers[index] = Some(NewName::None(reason));
                    }
                    return Ok(());
                }
            };
            let places = free.iter().map(|(_, name)| (folder, name.clone()));
            let places: Vec<_> = places.collect();
            let holders = self.holders_beside(database, &places, Some(moves)).await?;
            let held: HashSet<_> = holders.iter().map(|(_, (_, name), _)| name).collect();
            for (number, name) in &free {
                *next = number + 1;
                open.retain(|(_, limit)| limit > number);
                if open.is_empty() {
                    return Ok(());
                }
                let place = (folder, folded_path(name));
                match given.get(&place) {
                    _ if held.contains(name) => continue,
                    Some(other) if other == name => continue,
                    Some(_) => {
                        *next = *number;
                        for (index, _) in open {
                            answers[index] = Some(NewName::Later);
                        }
                        return Ok(());
                    }
                    None => {}
                }
                let (index, _) = open.remove(0);
                given.insert(place, name.clone());
                answers[index] = Some(match check_length(name) {
                    Ok(()) => NewName::Free(name.clone()),
                    Err(refusal) => NewName::None(refusal.into()),
                });
            }
            count = (count * 4).min(1000);
        }
    }
}

/// The rules for the names belong to the imports, so this function is here and
/// not at the archive.
impl Imports {
    /// The name that a template would give to the first file of a document, with
    /// its extension. Nothing is stored or moved. The name can be empty, and
    /// there is none if the template has a mistake or leads out of the folder.
    ///
    /// A record that the actor cannot see counts as missing.
    pub async fn try_file_name(
        &self,
        actor: &Actor,
        template: &str,
        document: i64,
    ) -> Result<Option<String>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let place = self.archive().templates().place(actor).await?;
        let settings = self.settings();
        let (zone, this) = (&settings.time_zone, Template::This(template));
        let data = data(self.archive(), actor, zone, document, this).await;
        let (template, values) = data.map_err(|error| match error {
            Error::NotFound | Error::Forbidden(_) => {
                Problems::one("document", unknown(Kind::Document, document)).into()
            }
            error => error,
        })?;
        let naming = Naming {
            template,
            removes_missing: settings.names.removes_missing,
            values,
            version: None,
        };
        let extension = extension(&naming.values.mime_type, false);
        let name = place.run(move |runner| naming.wanted(runner));
        match name.await {
            Ok(name) => Ok(name.map(|name| name + &extension)),
            Err(file_names::Error::Name(Refusal::Empty)) => Ok(Some(String::new())),
            // This says nothing about the template.
            Err(error @ file_names::Error::Process(_)) => Err(Error::TemplateProcess(error)),
            Err(error) => {
                let reason = reasons(&error);
                match error {
                    file_names::Error::Template(failure) if failure.is_too_much() => {
                        tracing::info!(user = actor.user_id(), "a tested template: {reason}");
                    }
                    _ => tracing::debug!("a tested template gives no name: {reason}"),
                }
                Ok(None)
            }
        }
    }
}
