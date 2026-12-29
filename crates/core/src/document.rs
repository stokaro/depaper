//! The documents of the archive. `docs/documents.md` explains how other parts
//! read and change them.

mod bulk;
pub(crate) mod bulk_task;
mod change;
pub(crate) mod creation;
pub(crate) mod custom_field;
mod facts;
mod field_fit;
mod field_query;
mod filter;
pub(crate) mod holders;
mod language;
pub(crate) mod naming;
mod note;
mod opening;
pub(crate) mod parts;
pub(crate) mod renewed;
mod selection;
mod sending;
pub(crate) mod stored;
mod suggestions;
mod tags;
pub(crate) mod version;

use depaper_database::sea_query::{Expr, ExprTrait};
use depaper_database::{Connection, FromRow};

pub use bulk::BulkInput;
pub use bulk_task::{BulkAction, BulkEdit};
pub use change::DocumentInput;
pub(crate) use change::{
    NumberProblem, change_from_form, change_whole, modified_at, move_into_trash, problem_of_number,
    these, touch,
};
pub(crate) use facts::EndOfRequest;
pub use facts::{Barcode, FileFacts};
pub use field_query::{FieldQuery, QueryProblem};
pub use filter::{Related, TimeOf};
pub use naming::FileNames;
pub use note::{NoteFormat, NoteInput};
pub use opening::{NotOpened, OpenedFile};
pub use parts::{CustomValue, Duplicate, FieldValue, Note, NoteAuthor, Version};
pub use selection::{DocumentCounts, DocumentSelection};
pub use stored::{DownloadVersion, FileCheck, Location, StoredVersion};
pub use suggestions::Suggestions;

use crate::object::FieldValues;
use crate::{Actor, Column, Date, Error, Kind, Object, Order, Reading, SearchHit, sharing};

/// A document with everything that belongs to it.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Document {
    pub id: i64,
    pub title: String,
    /// The date of the document, not of the import.
    pub created: Date,
    /// Microseconds since 1970, like every point in time.
    pub added_at: i64,
    pub modified_at: i64,
    /// Set while the document is in the trash.
    pub deleted_at: Option<i64>,
    pub correspondent_id: Option<i64>,
    pub document_type_id: Option<i64>,
    pub storage_path_id: Option<i64>,
    pub archive_serial_number: Option<i64>,
    /// The version that everybody gets who asks for no other one.
    pub current_file_id: i64,
    /// Whether the reader is the owner and has shared the document.
    pub is_shared_by_reader: bool,
    /// Only for a reader who may see the correspondent.
    #[sqlx(skip)]
    pub correspondent_name: Option<String>,
    #[sqlx(skip)]
    pub tags: Vec<i64>,
    /// The newest one first. The last one is the first file.
    #[sqlx(skip)]
    pub versions: Vec<Version>,
    /// The oldest one first. Empty for a reader who may not see notes.
    #[sqlx(skip)]
    pub notes: Vec<Note>,
    /// In the order in which the fields came to the document.
    #[sqlx(skip)]
    pub custom_fields: Vec<FieldValue>,
    /// The text of one version, if the reader asked for it.
    #[sqlx(skip)]
    pub content: String,
    /// With `Text::Page`, a file whose content is too large to keep with the
    /// other texts. Read it with `Archive::page_text` before sending this row.
    #[sqlx(skip)]
    pub deferred_text: Option<i64>,
    /// The pages of the same version.
    #[sqlx(skip)]
    pub page_count: Option<i32>,
    #[sqlx(skip)]
    pub duplicates: Vec<Duplicate>,
    /// Only in the list of a search.
    #[sqlx(skip)]
    pub hit: Option<SearchHit>,
    /// Only in the trash: the version that somebody has deleted without its
    /// document. Then `id` is the number of the version.
    #[sqlx(skip)]
    pub deleted_version: Option<Version>,
}

/// What a reader wants to know beyond the simple values. The default leaves out
/// what costs time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentDetails {
    pub text: Text,
    /// The ID of the version that `content` and `page_count` belong to. Without
    /// it, they belong to the newest one. A version of another document is an
    /// error like a missing document.
    pub version: Option<i64>,
    /// Whether to look for other documents with the same file.
    pub duplicates: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Text {
    #[default]
    None,
    /// The first characters.
    Beginning(u32),
    /// The complete text, with long values deferred until the row is sent.
    Page,
    All,
}

impl DocumentDetails {
    /// Everything about one document.
    pub fn all() -> Self {
        Self {
            text: Text::All,
            version: None,
            duplicates: true,
        }
    }
}

impl Document {
    pub const BY_ID: Order<Self> = Order::by("id");
    pub const BY_CREATED: Order<Self> = Order::by("created");
    pub const BY_ADDED: Order<Self> = Order::by("added_at");
    pub const BY_MODIFIED: Order<Self> = Order::by("modified_at");
    pub const BY_TITLE: Order<Self> = Order::by("title_sort");
    pub const BY_SERIAL_NUMBER: Order<Self> = Order::by_optional("archive_serial_number");
    pub const BY_OWNER: Order<Self> = Order::by_optional("owner_id");
    /// A document with a hidden correspondent counts as one without any. The
    /// same is true for the type and the storage path.
    pub const BY_CORRESPONDENT: Order<Self> = Order::by_optional("correspondent_name");
    pub const BY_DOCUMENT_TYPE: Order<Self> = Order::by_optional("document_type_name");
    pub const BY_STORAGE_PATH: Order<Self> = Order::by_optional("storage_path_name");
    /// The pages of the newest version.
    pub const BY_PAGE_COUNT: Order<Self> = Order::by_optional("page_count");
    /// The same for all documents if the reader may not see notes.
    pub const BY_NOTE_COUNT: Order<Self> = Order::by("note_count");

    /// The value of the custom field with this ID. The names of choices count, or their IDs
    /// for a reader who may not see custom fields. An amount counts with its number. The documents with a value are first in both directions, then
    /// the ones with the field.
    pub const fn by_field(id: i64) -> Order<Self> {
        Order::by_field(id)
    }

    pub const LONGEST_TITLE: usize = 128;
    pub const LARGEST_SERIAL_NUMBER: i64 = 4_294_967_295;

    /// The file that the document began with. It has the ID of the document.
    pub fn first_file(&self) -> Option<&Version> {
        self.versions.last()
    }

    pub fn version(&self, id: i64) -> Option<&Version> {
        self.versions.iter().find(|version| version.id == id)
    }

    /// The entry in the trash for one version of this document. It has the names
    /// of the document, so that a person finds it, and nothing else of it.
    pub(crate) fn deleted_version(&self, version: Version, deleted_at: i64) -> Self {
        Self {
            id: version.id,
            title: self.title.clone(),
            created: self.created,
            added_at: version.added_at,
            modified_at: version.added_at,
            deleted_at: Some(deleted_at),
            correspondent_id: None,
            document_type_id: None,
            storage_path_id: None,
            archive_serial_number: None,
            current_file_id: self.current_file_id,
            is_shared_by_reader: self.is_shared_by_reader,
            correspondent_name: self.correspondent_name.clone(),
            tags: Vec::new(),
            versions: self.versions.clone(),
            notes: Vec::new(),
            custom_fields: Vec::new(),
            content: String::new(),
            deferred_text: None,
            page_count: version.page_count,
            duplicates: Vec::new(),
            hit: None,
            deleted_version: Some(version),
        }
    }

    /// The name for a client who saves a file of this document: the date, the
    /// correspondent and the title. It is not the name in the media folder.
    pub fn file_name(&self, extension: &str) -> String {
        let correspondent = self.correspondent_name.as_deref();
        stored::file_name(self.created, correspondent, &self.title, extension)
    }
}

impl Object for Document {
    const KIND: Kind = Kind::Document;
    type Details = DocumentDetails;

    fn columns(reader: &Actor) -> Vec<Column> {
        let mut columns: Vec<_> = [
            "id",
            "title",
            "created",
            "added_at",
            "modified_at",
            "deleted_at",
            "correspondent_id",
            "document_type_id",
            "storage_path_id",
            "archive_serial_number",
            "current_file_id",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into();
        let is_owner = Self::KIND.column("owner_id").eq(reader.user_id());
        let is_shared = is_owner.and(sharing::is_shared(Self::KIND));
        let is_shared = Expr::case(is_shared, true).finally(false);
        columns.push(Column::computed("is_shared_by_reader", is_shared.into()));
        columns
    }

    fn order_values(reader: &Actor) -> Vec<Column> {
        Self::values_for_order(reader)
    }

    async fn field_values(
        connection: &mut Connection,
        reader: &Actor,
        field: i64,
    ) -> Result<FieldValues, Error> {
        field_query::order_values(connection, reader, field).await
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        documents: &mut [Self],
    ) -> Result<(), Error> {
        parts::complete(connection, reading, documents).await
    }
}
