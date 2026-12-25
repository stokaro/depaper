use depaper_database::sea_query::{Expr, ExprTrait};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use crate::label::{Label, LabelInput};
use crate::object::Change;
use crate::{
    Actor, Column, Editable, Error, Filter, Kind, Object, Order, Problems, TextMatch, label,
};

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
    type Details = ();

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = label::documents_of_row(reader, Self::KIND)
            .expr(Kind::Document.column("id").count())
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
}

impl Editable for DocumentType {
    const TAKEN: (&'static str, Text) = Label::TAKEN;
    type Input = LabelInput;

    fn changed(old: Option<&Self>, input: LabelInput) -> Result<Self, Problems> {
        Ok(Self {
            label: Label::changed(old.map(|old| &old.label), input)?,
            document_count: old.map_or(0, |old| old.document_count),
        })
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        self.label.values()
    }

    async fn hold_documents(
        connection: &mut Connection,
        id: i64,
        change: Option<(&Self, &Self::Input)>,
    ) -> Result<(), Error> {
        match change {
            Some(_) => Ok(()),
            None => label::hold_documents(connection, Self::KIND, &[id]).await,
        }
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        label::before_deletion(change, Self::KIND, &[&self.label]).await
    }
}
