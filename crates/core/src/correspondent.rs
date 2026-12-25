use depaper_database::sea_query::{Expr, ExprTrait};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use crate::label::{Label, LabelInput};
use crate::object::Change;
use crate::{
    Actor, Column, Date, Editable, Error, Filter, Kind, Object, Order, Problems, TextMatch, label,
};

/// Who a document comes from or goes to.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Correspondent {
    #[sqlx(flatten)]
    pub label: Label,
    /// The documents of this correspondent that the reader can see.
    pub document_count: i64,
    /// The newest date of these documents.
    pub last_correspondence: Option<Date>,
}

impl Correspondent {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");
    pub const BY_MATCH_TEXT: Order<Self> = Order::by("match_text");
    pub const BY_MATCH_ALGORITHM: Order<Self> = Order::by("match_algorithm");
    pub const BY_DOCUMENT_COUNT: Order<Self> = Order::by("document_count");
    pub const BY_LAST_CORRESPONDENCE: Order<Self> = Order::by("last_correspondence");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }
}

impl Object for Correspondent {
    const KIND: Kind = Kind::Correspondent;
    type Details = ();

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = label::documents_of_row(reader, Self::KIND);
        let count = documents
            .clone()
            .expr(Kind::Document.column("id").count())
            .take();
        let last = documents
            .clone()
            .expr(Kind::Document.column("created").max())
            .take();
        let mut columns: Vec<_> = Label::COLUMNS
            .map(|name| Column::stored(Self::KIND, name))
            .into();
        columns.push(Column::computed("document_count", count.into()));
        columns.push(Column::computed("last_correspondence", last.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.label.id
    }
}

impl Editable for Correspondent {
    const TAKEN: (&'static str, Text) = Label::TAKEN;
    type Input = LabelInput;

    fn changed(old: Option<&Self>, input: LabelInput) -> Result<Self, Problems> {
        Ok(Self {
            label: Label::changed(old.map(|old| &old.label), input)?,
            document_count: old.map_or(0, |old| old.document_count),
            last_correspondence: old.and_then(|old| old.last_correspondence),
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
