//! The files that an operation reads.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_texts::Text;
use serde::{Deserialize, Serialize};

use super::{PageEdit, SourceMode};
use crate::access::column;
use crate::document::parts::FILES;
use crate::{Access, Action, Actor, Error, Kind, Problems, Right};

/// A file that a user has selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selected {
    /// The one that the user has sent. The name of a joined file has it.
    pub number: i64,
    pub document: i64,
    /// Nothing stands for the newest file at the moment of the work. Another
    /// operation that was sent before can still make a newer one.
    pub file: Option<i64>,
    /// The newest file at the request, if `file` has a number.
    pub newest: Option<i64>,
}

/// What the check of a request needs to know about a file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chosen {
    pub number: i64,
    pub document: i64,
    pub file: i64,
    /// The newest file of the document. The user can select an older one.
    pub newest: i64,
    /// Nothing if nobody could count the pages.
    pub page_count: Option<i32>,
}

/// Finds the files for these numbers, in the order of the list. Each number is
/// the one of a document or of a version. Nobody learns here that a document
/// exists which they cannot see.
pub(crate) async fn choose(
    connection: &mut Connection,
    actor: &Actor,
    numbers: &[i64],
    mode: SourceMode,
) -> Result<Vec<Chosen>, Error> {
    let documents = || Alias::new(Kind::Document.place().table);
    let selected = Alias::new("selected");
    let of_selected = |name: &str| Expr::col((selected.clone(), Alias::new(name)));
    // The row of the file that counts.
    let is_source = match mode {
        SourceMode::LatestVersion => {
            column(FILES, "id").equals((documents(), Alias::new("current_file_id")))
        }
        SourceMode::ExplicitSelection | SourceMode::Displayed { .. } => {
            column(FILES, "id").equals((selected.clone(), Alias::new("id")))
        }
    };
    let is_named = connection.system().id_in_set(of_selected("id"), numbers);
    let rows = Query::select()
        .expr_as(of_selected("id"), Alias::new("number"))
        .exprs(["document_id", "id", "page_count"].map(|name| column(FILES, name)))
        .expr(Kind::Document.column("current_file_id"))
        .from_as(Alias::new(FILES), selected.clone())
        .inner_join(
            documents(),
            Kind::Document
                .column("id")
                .equals((selected.clone(), Alias::new("document_id"))),
        )
        .inner_join(Alias::new(FILES), is_source)
        .and_where(is_named)
        .and_where(of_selected("deleted_at").is_null())
        .cond_where(Kind::Document.exists())
        .cond_where(actor.condition(Access::See, Kind::Document))
        .take();
    let rows: Vec<(i64, i64, i64, Option<i32>, i64)> = connection.fetch_all(&rows).await?;
    let rows: BTreeMap<_, _> = rows
        .into_iter()
        .map(|(number, document, file, page_count, newest)| {
            let chosen = Chosen {
                number,
                document,
                file,
                newest,
                page_count,
            };
            (number, chosen)
        })
        .collect();
    let chosen = numbers.iter().map(|number| rows.get(number).copied());
    let chosen: Option<Vec<_>> = chosen.collect();
    let chosen = chosen.ok_or_else(not_unique)?;
    if let SourceMode::Displayed { document, newest } = mode
        && !matches!(&chosen[..], [file] if file.document == document && file.newest == newest)
    {
        return Err(Error::NotFound);
    }
    // Two numbers can lead to the same file.
    let files: BTreeSet<_> = chosen.iter().map(|chosen| chosen.file).collect();
    match files.len() == numbers.len() {
        true => Ok(chosen),
        false => Err(not_unique()),
    }
}

/// One of the files is not there, or it is there twice.
pub(super) fn not_unique() -> Error {
    Problems::one("documents", Text::DocumentsNotUnique).into()
}

/// The rights for an operation: before its task is written, and again when the
/// work is done.
pub(crate) async fn require(
    connection: &mut Connection,
    actor: &Actor,
    rights: Rights,
    documents: &[i64],
) -> Result<(), Error> {
    rights.check(actor)?;
    actor
        .require_all(connection, rights.access(), Kind::Document, documents)
        .await
}

/// Whether all these files are still there when the work is done. A new file
/// must not bring back the pages of a version that somebody has deleted.
pub(crate) async fn require_files(
    connection: &mut Connection,
    chosen: &[Chosen],
) -> Result<(), Error> {
    let files: Vec<_> = chosen.iter().map(|chosen| chosen.file).collect();
    let there = Query::select()
        .columns(["id", "document_id"].map(Alias::new))
        .from(Alias::new(FILES))
        .and_where(connection.system().id_in_set(column(FILES, "id"), &files))
        .and_where(column(FILES, "deleted_at").is_null())
        .take();
    let there: BTreeMap<i64, i64> = connection.fetch_all(&there).await?.into_iter().collect();
    let is_there = |chosen: &Chosen| there.get(&chosen.file) == Some(&chosen.document);
    match chosen.iter().all(is_there) {
        true => Ok(()),
        false => Err(Error::NotFound),
    }
}

/// What an operation needs besides the right to change documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rights {
    adds: bool,
    deletes: bool,
    /// Only the owner may do it, or anybody who may change documents if there is
    /// no owner. A shared right is not enough.
    owns: bool,
}

impl Rights {
    pub fn for_edit(edit: &PageEdit) -> Self {
        let deletes = edit.deletes();
        Self {
            adds: edit.adds(),
            deletes,
            owns: deletes || !matches!(edit, PageEdit::Merge(_) | PageEdit::Split { .. }),
        }
    }

    /// The old documents are gone after it.
    pub fn for_versions() -> Self {
        Self {
            adds: false,
            deletes: true,
            owns: true,
        }
    }

    /// The rights that do not depend on a document.
    pub fn check(self, actor: &Actor) -> Result<(), Error> {
        if self.adds {
            actor.require(Right::To(Action::Add, Kind::Document))?;
        }
        if self.deletes {
            actor.require(Right::To(Action::Delete, Kind::Document))?;
        }
        actor.require(Right::To(self.access().action(), Kind::Document))
    }

    /// The right for each of the documents.
    pub fn access(self) -> Access {
        match self.owns {
            true => Access::Share,
            false => Access::Change,
        }
    }
}
