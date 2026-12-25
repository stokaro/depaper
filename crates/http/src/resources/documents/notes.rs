//! The notes of a document or of one of its versions. Each answer has all notes
//! that are there now.

use std::collections::BTreeMap;

use axum::Json;
use depaper_core::{Action, Kind, Note, NoteFormat, NoteInput};

use super::NoteJson;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Parameter, Permission};
use crate::texts::{Text, Texts};

const ID: &str = "id";

pub(super) fn endpoint() -> Endpoint<Call> {
    let id = Parameter::number(ID, "Required. The ID of the note that goes away");
    Endpoint::new("documents/{id}/notes/", Permission::ByMethod(Kind::Note))
        .get("list", list)
        .post("create", add)
        .delete("destroy", delete)
        .parameters(vec![id])
}

async fn list(call: Call) -> Result<Json<Vec<NoteJson>>, Failure> {
    let archive = &call.request.state.archive;
    let notes = archive.notes(&call.actor, call.request.id()?);
    Ok(answer(notes.await?, &call))
}

async fn add(call: Call, body: Body<NoteInput>) -> Result<Json<Vec<NoteJson>>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.check_notes(&call.actor, Action::Add, id).await?;
    let input = body.read(&call.request).await?;
    let notes = archive.add_note(&call.actor, id, &input);
    Ok(answer(notes.await?, &call))
}

async fn delete(call: Call) -> Result<Json<Vec<NoteJson>>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.check_notes(&call.actor, Action::Delete, id).await?;
    let given = call.request.query.get(ID).unwrap_or_default().trim();
    if given.is_empty() {
        return Err(wrong_id(Text::FieldRequired));
    }
    // A number that no note can have is no typing mistake.
    let is_number = given
        .strip_prefix(['-', '+'])
        .unwrap_or(given)
        .bytes()
        .all(|digit| digit.is_ascii_digit());
    let note = match given.parse() {
        Ok(note) => note,
        Err(_) if is_number && given.len() > 1 => return Err(Failure::not_found()),
        Err(_) => return Err(wrong_id(Text::NoWholeNumber)),
    };
    let notes = archive.delete_note(&call.actor, id, note);
    Ok(answer(notes.await?, &call))
}

/// The parameter has one text here in place of a list.
fn wrong_id(problem: Text) -> Failure {
    Failure::Invalid(BTreeMap::from([(ID.into(), Texts::One(problem))]))
}

fn answer(notes: Vec<Note>, call: &Call) -> Json<Vec<NoteJson>> {
    let notes = notes.into_iter().map(|note| NoteJson::new(note, call));
    Json(notes.collect())
}

impl Input for NoteInput {
    fn name() -> String {
        "NoteCreate".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let words = [
            ("plain", NoteFormat::Plain),
            ("markdown", NoteFormat::Markdown),
        ];
        let content = fields.field("note").required().long_text();
        Self {
            content: content.unwrap_or_default(),
            format: fields.field("format").word(&words).unwrap_or_default(),
        }
    }
}
