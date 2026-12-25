//! Notes: what users write about a document without a change of the document
//! itself. Nobody can change a note, only delete it and write another one.
//!
//! An old installation can have notes about a single version. They are in the
//! list of this version, and not in the one of the document.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_texts::Text;
use serde_json::json;

use super::parts::{NOTES, notes_with};
use super::version::{finish, hold, main_document, require};
use super::{Kind, Note};
use crate::access::column;
use crate::history::NOTHING;
use crate::object::repeated;
use crate::{Access, Action, Actor, Archive, Error, Problems, Right, now};

/// How a reader sees the text of a note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteFormat {
    #[default]
    Plain,
    Markdown,
}

impl NoteFormat {
    fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Markdown => "markdown",
        }
    }
}

/// A new note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteInput {
    pub content: String,
    pub format: NoteFormat,
}

/// Whether the actor may add or delete a note of any document that they may
/// change. A document that nobody can see is one that nobody can change.
fn require_ever(actor: &Actor, action: Action) -> Result<(), Error> {
    actor.require(Right::To(action, Kind::Note))?;
    actor.require(Right::To(Action::View, Kind::Document))?;
    actor.require(Right::To(Action::Change, Kind::Document))
}

/// All notes of a document or of one of its versions, for this reader.
async fn list(
    connection: &mut Connection,
    reader: &Actor,
    document: i64,
    file: i64,
) -> Result<Vec<Note>, Error> {
    let mut notes = notes_with(connection, reader, are_of(document, file)).await?;
    Ok(notes.remove(&document).unwrap_or_default())
}

/// The first file has the ID of the document, and no notes of its own.
fn are_of(document: i64, file: i64) -> Expr {
    let of_document = column(NOTES, "document_id").eq(document);
    let version = column(NOTES, "file_id");
    of_document.and(match file == document {
        true => version.is_null(),
        false => version.eq(file),
    })
}

impl Archive {
    /// The notes of a document, the oldest first. `file` is the document or one
    /// of its versions.
    pub async fn notes(&self, actor: &Actor, file: i64) -> Result<Vec<Note>, Error> {
        actor.require(Right::To(Action::View, Kind::Note))?;
        actor.require(Right::To(Action::View, Kind::Document))?;
        let mut connection = self.database().connection().await?;
        let document = main_document(&mut connection, file).await?;
        require(&mut connection, actor, Access::See, document).await?;
        list(&mut connection, actor, document, file).await
    }

    /// Whether the actor may add a note here, or delete one. A request asks
    /// before it reads what the client sent.
    pub async fn check_notes(&self, actor: &Actor, action: Action, file: i64) -> Result<(), Error> {
        require_ever(actor, action)?;
        let mut connection = self.database().connection().await?;
        let document = main_document(&mut connection, file).await?;
        require(&mut connection, actor, Access::Change, document).await
    }

    /// Adds a note, and returns all notes that the actor can see then.
    pub async fn add_note(
        &self,
        actor: &Actor,
        file: i64,
        input: &NoteInput,
    ) -> Result<Vec<Note>, Error> {
        require_ever(actor, Action::Add)?;
        let content = input.content.trim();
        if content.is_empty() {
            return Err(Problems::one("note", Text::FieldEmpty).into());
        }
        let notes = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let document = hold(&mut transaction, actor, Access::Change, file).await?;
            let columns = [
                "document_id",
                "file_id",
                "author_id",
                "created_at",
                "format",
                "content",
            ];
            let insert = Query::insert()
                .into_table(Alias::new(NOTES))
                .columns(columns.map(Alias::new))
                .values_panic([
                    document.into(),
                    (file != document).then_some(file).into(),
                    actor.user_id().into(),
                    now().into(),
                    input.format.name().into(),
                    content.into(),
                ])
                .take();
            let note = transaction.insert(&insert).await?;
            let changes = json!({ "Note Added": [NOTHING, note] });
            let mut change = self.change(&mut transaction, actor);
            finish(&mut change, (document, file), &changes).await?;
            let notes = list(&mut transaction, actor, document, file).await?;
            transaction.commit().await?;
            Ok(notes)
        });
        let notes = notes.await?;
        self.ring();
        Ok(notes)
    }

    /// Deletes a note, also one that somebody else has written, and returns the
    /// others. A note of another document or version is a missing one.
    pub async fn delete_note(
        &self,
        actor: &Actor,
        file: i64,
        note: i64,
    ) -> Result<Vec<Note>, Error> {
        require_ever(actor, Action::Delete)?;
        let notes = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let document = hold(&mut transaction, actor, Access::Change, file).await?;
            let delete = Query::delete()
                .from_table(Alias::new(NOTES))
                .and_where(column(NOTES, "id").eq(note))
                .and_where(are_of(document, file))
                .take();
            if transaction.execute(&delete).await? == 0 {
                return Err(Error::NotFound);
            }
            let changes = json!({ "Note Deleted": [note, NOTHING] });
            let mut change = self.change(&mut transaction, actor);
            finish(&mut change, (document, file), &changes).await?;
            let notes = list(&mut transaction, actor, document, file).await?;
            transaction.commit().await?;
            Ok(notes)
        });
        let notes = notes.await?;
        self.ring();
        Ok(notes)
    }
}
