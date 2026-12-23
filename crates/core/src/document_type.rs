use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Expr, ExprTrait};

use crate::access::column;
use crate::label::{Label, LabelInput};
use crate::{Actor, Column, Filter, Kind, Object, Order, Problems, TextMatch};

/// What a document is, for example an invoice.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct DocumentType {
    #[sqlx(flatten)]
    pub label: Label,
    /// The documents of this type that the reader can see.
    pub document_count: i64,
}

impl DocumentType {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");
    pub const BY_MATCH_TEXT: Order<Self> = Order::by("match_text");
    pub const BY_MATCH_ALGORITHM: Order<Self> = Order::by("match_algorithm");
    pub const BY_DOCUMENT_COUNT: Order<Self> = Order::by("document_count");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }
}

impl Object for DocumentType {
    const KIND: Kind = Kind::DocumentType;
    const TAKEN: (&'static str, &'static str) = Label::TAKEN;
    type Input = LabelInput;

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = reader
            .visible(Kind::Document)
            .expr(Expr::col(Alias::new("id")).count())
            .and_where(
                column("depaper_documents", "document_type_id")
                    .equals((Alias::new("depaper_document_types"), Alias::new("id"))),
            )
            .take();
        let mut columns: Vec<_> = Label::COLUMNS
            .map(|name| Column::stored(Self::KIND, name))
            .into();
        columns.push(Column::computed("document_count", documents.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.label.id
    }

    fn changed(old: Option<&Self>, input: LabelInput) -> Result<Self, Problems> {
        Ok(Self {
            label: Label::changed(old.map(|old| &old.label), input)?,
            document_count: old.map_or(0, |old| old.document_count),
        })
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        self.label.values()
    }
}
