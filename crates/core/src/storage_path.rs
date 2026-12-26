use depaper_database::sea_query::{Expr, ExprTrait};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use crate::label::{self, Label, LabelInput};
use crate::object::Change;
use crate::{
    Actor, Archive, Column, Editable, Error, Filter, Kind, Object, Order, Problems, TextMatch,
    moves,
};

/// A rule for the place of the files of a document.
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

    pub fn with_path(path: TextMatch) -> Filter<Self> {
        Filter::stored_text("path", path)
    }

    /// Whether a document with this storage path can get another file name after
    /// the change. The template can contain the name of the storage path.
    fn gives_other_names(&self, old: &Self) -> bool {
        (&self.path, &self.label.name) != (&old.path, &old.label.name)
    }
}

/// What a client can set. A template with a mistake is refused.
#[derive(Clone, Debug, Default)]
pub struct StoragePathInput {
    pub label: LabelInput,
    pub path: Option<String>,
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

impl Editable for StoragePath {
    const TAKEN: (&'static str, Text) = Label::TAKEN;
    type Input = StoragePathInput;

    fn changed(old: Option<&Self>, input: StoragePathInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let path = input.path.or(old.map(|old| old.path.clone()));
        if path.is_none() {
            problems.add("path", Text::FieldRequired);
        }
        let label = match Label::changed(old.map(|old| &old.label), input.label) {
            Ok(label) => label,
            Err(others) => {
                problems.extend(others);
                return Err(problems);
            }
        };
        problems.into_result(Self {
            label,
            path: path.unwrap_or_default(),
            document_count: old.map_or(0, |old| old.document_count),
        })
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let mut values = self.label.values();
        values.push(("path", self.path.as_str().into()));
        values
    }

    /// Tries a new template. An old installation can have one that Depaper
    /// refuses, and clients send back what they received.
    async fn prepare(
        archive: &Archive,
        actor: &Actor,
        old: Option<&Self>,
        input: &mut StoragePathInput,
    ) -> Result<(), Error> {
        let Some(path) = &mut input.path else {
            return Ok(());
        };
        if old.is_none_or(|old| old.path != *path) {
            *path = archive.tried_template(actor, path).await?;
        }
        Ok(())
    }

    async fn hold_documents(
        connection: &mut Connection,
        id: i64,
        change: Option<(&Self, &Self::Input)>,
    ) -> Result<(), Error> {
        let stays = |(old, new): (&Self, &StoragePathInput)| {
            let is_same =
                |new: &Option<String>, old: &String| new.as_ref().is_none_or(|new| new == old);
            is_same(&new.path, &old.path) && is_same(&new.label.name, &old.label.name)
        };
        match change.is_some_and(stays) {
            true => Ok(()),
            false => label::hold_documents(connection, Self::KIND, &[id]).await,
        }
    }

    /// The files of all documents of this storage path get other names, later
    /// and one after the other.
    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        if old.is_none_or(|old| !self.gives_other_names(old)) {
            return Ok(());
        }
        let documents = label::documents_with(change.connection.system(), Self::KIND, &[id]);
        let documents = label::lock_documents(change.connection, documents).await?;
        moves::mark(change.connection, &documents).await
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        label::before_deletion(change, Self::KIND, &[&self.label]).await
    }
}
