use depaper_database::FromRow;
use depaper_database::sea_query::ExprTrait;

use crate::label::{self, Label};
use crate::{Actor, Column, Filter, Kind, Object, Order, TextMatch};

/// A rule for the place of the files of a document. It can only be read. #98
/// brings the changes, because they move files.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct StoragePath {
    #[sqlx(flatten)]
    pub label: Label,
    /// The template of the file name.
    pub path: String,
    /// The documents with this path that the reader can see.
    pub document_count: i64,
}

impl StoragePath {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");
    pub const BY_PATH: Order<Self> = Order::by("path");
    pub const BY_MATCH_TEXT: Order<Self> = Order::by("match_text");
    pub const BY_MATCH_ALGORITHM: Order<Self> = Order::by("match_algorithm");
    pub const BY_DOCUMENT_COUNT: Order<Self> = Order::by("document_count");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }
}

impl Object for StoragePath {
    const KIND: Kind = Kind::StoragePath;
    type Details = ();

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = label::documents_of_row(reader, Self::KIND)
            .expr(Kind::Document.column("id").count())
            .take();
        let stored = Label::COLUMNS.into_iter().chain(["path"]);
        let mut columns: Vec<_> = stored
            .map(|name| Column::stored(Self::KIND, name))
            .collect();
        columns.push(Column::computed("document_count", documents.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.label.id
    }
}
