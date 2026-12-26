//! What tags, correspondents, document types and storage paths have in common:
//! a name, and a text that finds the documents they belong to.

mod many;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use depaper_database::{Connection, System, folded, sort_key};
use depaper_texts::Text;
use serde_json::json;
use unicode_normalization::UnicodeNormalization;

use crate::access::column;
use crate::document::parts::{TAGS, VALUES};
use crate::object::{Change, lock_rows};
use crate::{Actor, Error, Kind, Problems, history, moves, search, workflow};

pub use many::{LabelSelection, ManyChanged};

/// How the text of a label finds documents. The numbers are the ones of the
/// API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MatchAlgorithm {
    None = 0,
    AnyWord = 1,
    AllWords = 2,
    ExactText = 3,
    RegularExpression = 4,
    SimilarText = 5,
    Automatic = 6,
}

/// A change of a label. A field with `None` keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelInput {
    pub name: Option<String>,
    pub match_text: Option<String>,
    pub match_algorithm: Option<MatchAlgorithm>,
    pub match_ignores_case: Option<bool>,
}

/// The columns that all labels have.
#[derive(Clone, Debug, PartialEq, Eq, depaper_database::FromRow)]
pub struct Label {
    pub id: i64,
    pub name: String,
    pub match_text: String,
    match_algorithm: i32,
    pub match_ignores_case: bool,
}

impl Label {
    pub(crate) const COLUMNS: [&str; 5] = [
        "id",
        "name",
        "match_text",
        "match_algorithm",
        "match_ignores_case",
    ];

    pub(crate) const TAKEN: (&str, Text) = ("error", Text::NameTaken);

    pub fn match_algorithm(&self) -> i32 {
        self.match_algorithm
    }

    /// The name in a form for file names and addresses.
    pub fn slug(&self) -> String {
        slug(&self.name)
    }

    pub(crate) fn changed(old: Option<&Self>, input: LabelInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let name = input.name.or(old.map(|old| old.name.clone()));
        if name.is_none() {
            problems.add("name", Text::FieldRequired);
        }
        let label = Self {
            id: old.map_or(0, |old| old.id),
            name: name.unwrap_or_default(),
            match_text: input
                .match_text
                .or(old.map(|old| old.match_text.clone()))
                .unwrap_or_default(),
            match_algorithm: input
                .match_algorithm
                .map(|algorithm| algorithm as i32)
                .or(old.map(|old| old.match_algorithm))
                .unwrap_or(MatchAlgorithm::AnyWord as i32),
            match_ignores_case: input
                .match_ignores_case
                .or(old.map(|old| old.match_ignores_case))
                .unwrap_or(true),
        };
        // An old installation can have expressions that Depaper cannot search for. They
        // must not get in the way of a change of the name. For a new one, the user hears it
        // here, because later only the log says why the rule finds nothing.
        let rule = |label: &Self| (label.match_algorithm, label.match_text.clone());
        if label.match_algorithm == MatchAlgorithm::RegularExpression as i32
            && old.map(rule) != Some(rule(&label))
            && let Err(mistake) = depaper_matching::check(&label.match_text)
        {
            let reason = mistake.to_string();
            problems.add("match", Text::WrongExpression { reason });
        }
        problems.into_result(label)
    }

    pub(crate) fn values(&self) -> Vec<(&'static str, Expr)> {
        vec![
            ("name", self.name.as_str().into()),
            ("name_sort", sort_key(&self.name).into()),
            ("name_fold", folded(&self.name).into()),
            ("match_text", self.match_text.as_str().into()),
            ("match_algorithm", self.match_algorithm.into()),
            ("match_ignores_case", self.match_ignores_case.into()),
        ]
    }
}

/// What all labels have, for these IDs. They follow their names.
pub(crate) async fn read(
    connection: &mut Connection,
    kind: Kind,
    ids: &[i64],
) -> Result<Vec<Label>, Error> {
    let of_these = connection.system().id_in_set(kind.column("id"), ids);
    let labels = Query::select()
        .exprs(Label::COLUMNS.map(|name| kind.column(name)))
        .from(Alias::new(kind.place().table))
        .and_where(of_these)
        .order_by_expr(kind.column("name_sort"), Order::Asc)
        .take();
    Ok(connection.fetch_all(&labels).await?)
}

/// The column of a document that names its label. Tags have a table of their
/// own.
fn field(kind: Kind) -> &'static str {
    match kind {
        Kind::Correspondent => "correspondent_id",
        Kind::DocumentType => "document_type_id",
        Kind::StoragePath => "storage_path_id",
        _ => unreachable!("{kind:?} has no column in the table of documents"),
    }
}

/// The table that says which documents have an object of this kind, and its
/// column for the object. A document can have several tags and custom fields.
fn table_between(kind: Kind) -> Option<(&'static str, &'static str)> {
    match kind {
        Kind::Tag => Some((TAGS, "tag_id")),
        Kind::CustomField => Some((VALUES, "field_id")),
        _ => None,
    }
}

/// The documents that the reader can see and that have the object of the row
/// around this query.
pub(crate) fn documents_of_row(reader: &Actor, kind: Kind) -> SelectStatement {
    let label = (Alias::new(kind.place().table), Alias::new("id"));
    let mut documents = reader.visible(Kind::Document);
    match table_between(kind) {
        Some((table, name)) => documents
            .inner_join(
                Alias::new(table),
                column(table, "document_id")
                    .equals((Alias::new("depaper_documents"), Alias::new("id"))),
            )
            .and_where(column(table, name).equals(label)),
        None => documents.and_where(Kind::Document.column(field(kind)).equals(label)),
    };
    documents
}

/// Which documents have which objects of this kind.
fn assigned(kind: Kind) -> history::Assigned {
    match table_between(kind) {
        Some((table, object)) => (table, "document_id", object),
        None => ("depaper_documents", "id", field(kind)),
    }
}

/// All documents with one of these labels or custom fields, also the ones in the
/// trash.
pub(crate) fn documents_with(system: System, kind: Kind, ids: &[i64]) -> SelectStatement {
    let (table, document, label) = assigned(kind);
    Query::select()
        .distinct()
        .expr_as(Expr::col(Alias::new(document)), Alias::new("id"))
        .from(Alias::new(table))
        .and_where(system.id_in_set(Expr::col(Alias::new(label)), ids))
        .take()
}

/// Keeps everybody from changing these documents until the end of the
/// transaction, in the order of the IDs. The query has their IDs in its only
/// column. If it finds the documents of a label, then the caller has locked the
/// label before, so no other document can get it either.
///
/// The result has their IDs.
pub(crate) async fn lock_documents(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<Vec<i64>, Error> {
    // The two statements are apart, because MariaDB refuses to lock a row that
    // changed since the same statement read something else.
    let documents: Vec<(i64,)> = connection.fetch_all(&documents).await?;
    let documents: Vec<_> = documents.into_iter().map(|(id,)| id).collect();
    lock_these(connection, &documents).await?;
    Ok(documents)
}

/// Whoever changes documents together with their labels calls this before the
/// lock of the labels. A change of a document locks the document first too, and
/// then the tags that it gets. With another order here, the two could wait for
/// each other.
///
/// Until the labels are locked, another document can still get one of them. So
/// the caller locks the documents once more after that, with
/// [`lock_documents`]. For such a document the order is wrong, and `repeated`
/// remains the way out.
pub(crate) async fn hold_documents(
    connection: &mut Connection,
    kind: Kind,
    labels: &[i64],
) -> Result<(), Error> {
    let documents = documents_with(connection.system(), kind, labels);
    lock_documents(connection, documents).await?;
    Ok(())
}

/// Like `lock_documents`, for a list of IDs. A document that does not exist is
/// no error.
pub(crate) async fn lock_these(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<(), Error> {
    let rows = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::Document.place().table))
        .take();
    lock_rows::<(i64,)>(connection, &rows, documents).await?;
    Ok(())
}

/// The documents lose the labels. The database does that by itself, but not
/// the rest. After the commit, somebody has to look at the names of the files.
pub(crate) async fn before_deletion(
    change: &mut Change<'_>,
    kind: Kind,
    labels: &[&Label],
) -> Result<(), Error> {
    let ids: Vec<_> = labels.iter().map(|label| label.id).collect();
    let system = change.connection.system();
    let documents = documents_with(system, kind, &ids);
    let documents = lock_documents(change.connection, documents).await?;
    // The files can have the names of the labels. Afterwards nobody knows
    // anymore that one of them was hidden from the owner of a document.
    moves::mark(change.connection, &documents).await?;
    let lost = labels.iter().map(|label| {
        let changes = match kind {
            Kind::Tag => history::tags(false, &[label]),
            _ => json!({ kind.in_words().replace(' ', "_"): [label.id.to_string(), "None"] }),
        };
        (label.id, changes)
    });
    let lost: Vec<_> = lost.collect();
    history::record_for_each(change, assigned(kind), &lost).await?;
    let documents = documents_with(system, kind, &ids);
    search::update_later(change.connection, documents).await?;
    workflow::before_deletion(change, kind, ids).await
}

/// Lowercase ASCII letters, digits, `_` and single hyphens. Accents are
/// removed, and characters without a form in ASCII too.
pub(crate) fn slug(name: &str) -> String {
    let mut slug = String::new();
    for character in name.nfkd().filter(char::is_ascii) {
        match character {
            'a'..='z' | '0'..='9' | '_' => slug.push(character),
            'A'..='Z' => slug.push(character.to_ascii_lowercase()),
            // Several of them in a row become one.
            '-' | ' ' | '\t'..='\r' if !slug.ends_with('-') => slug.push('-'),
            _ => {}
        }
    }
    slug.trim_matches(['-', '_']).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_has_only_simple_characters() {
        for (name, expected) in [
            ("Ünï & Söhne/GmbH", "uni-sohnegmbh"),
            ("  Tax -- 2026  ", "tax-2026"),
            ("a\nb", "a-b"),
            ("1.5", "15"),
            ("snake_case", "snake_case"),
            ("発票", ""),
        ] {
            assert_eq!(slug(name), expected, "{name}");
        }
    }

    #[test]
    fn a_new_label_has_defaults() {
        let input = LabelInput {
            name: Some("Invoice".into()),
            ..Default::default()
        };
        let label = Label::changed(None, input).unwrap();
        assert_eq!(label.match_algorithm(), 1);
        assert!(label.match_ignores_case && label.match_text.is_empty());
    }

    #[test]
    fn the_result_of_a_change_must_be_a_regular_expression() {
        let old = Label {
            id: 7,
            name: "Invoice".into(),
            match_text: "(".into(),
            match_algorithm: 1,
            match_ignores_case: true,
        };
        let input = LabelInput {
            match_algorithm: Some(MatchAlgorithm::RegularExpression),
            ..Default::default()
        };
        let problems = Label::changed(Some(&old), input).unwrap_err();
        let fields: Vec<_> = problems.into_iter().map(|problem| problem.field).collect();
        assert_eq!(fields, ["match"]);

        let old = Label {
            match_algorithm: 4,
            ..old
        };
        let input = LabelInput {
            name: Some("Bill".into()),
            ..Default::default()
        };
        assert_eq!(Label::changed(Some(&old), input).unwrap().name, "Bill");
    }
}
