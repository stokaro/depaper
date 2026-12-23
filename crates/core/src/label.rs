//! What tags, correspondents, document types and storage paths have in common:
//! a name, and a text that finds the documents they belong to.

use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, LockType, Order, Query, SelectStatement,
};
use depaper_database::{Connection, System, folded, sort_key};
use fancy_regex::Regex;
use serde_json::json;
use unicode_normalization::UnicodeNormalization;

use crate::access::column;
use crate::object::Change;
use crate::{Actor, Error, Kind, Problems, history, search, workflow};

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

    pub(crate) const TAKEN: (&str, &str) = (
        "error",
        "An object with this name and this owner exists already.",
    );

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
            problems.add("name", "This field is required.");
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
        // An old installation can have expressions that Depaper cannot read.
        // They must not get in the way of a change of the name.
        let rule = |label: &Self| (label.match_algorithm, label.match_text.clone());
        if label.match_algorithm == MatchAlgorithm::RegularExpression as i32
            && old.map(rule) != Some(rule(&label))
            && let Err(error) = Regex::new(&label.match_text)
        {
            problems.add(
                "match",
                format!("This is not a regular expression that Depaper can use: {error}"),
            );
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

/// The column of a document that names its label. Tags have a table of their
/// own.
fn field(kind: Kind) -> &'static str {
    match kind {
        Kind::Correspondent => "correspondent_id",
        Kind::DocumentType => "document_type_id",
        _ => unreachable!("{kind:?} has no column in the table of documents"),
    }
}

/// The documents that the reader can see and that have the label of the row
/// around this query.
pub(crate) fn documents_of_row(reader: &Actor, kind: Kind) -> SelectStatement {
    let label = (Alias::new(kind.place().table), Alias::new("id"));
    let mut documents = reader.visible(Kind::Document);
    if kind == Kind::Tag {
        documents
            .inner_join(
                Alias::new("depaper_document_tags"),
                column("depaper_document_tags", "document_id")
                    .equals((Alias::new("depaper_documents"), Alias::new("id"))),
            )
            .and_where(column("depaper_document_tags", "tag_id").equals(label));
    } else {
        documents.and_where(Kind::Document.column(field(kind)).equals(label));
    }
    documents
}

/// All documents with one of these labels, also the ones in the trash.
pub(crate) fn documents_with(system: System, kind: Kind, ids: &[i64]) -> SelectStatement {
    let (table, document, label) = match kind {
        Kind::Tag => ("depaper_document_tags", "document_id", "tag_id"),
        _ => ("depaper_documents", "id", field(kind)),
    };
    Query::select()
        .distinct()
        .expr_as(Expr::col(Alias::new(document)), Alias::new("id"))
        .from(Alias::new(table))
        .and_where(system.id_in_set(Expr::col(Alias::new(label)), ids))
        .take()
}

/// Keeps everybody from changing the documents with these labels until the end
/// of the transaction, in the order of the IDs. The caller has locked the
/// labels before, so no other document can get one of them either.
pub(crate) async fn lock_documents(
    connection: &mut Connection,
    kind: Kind,
    labels: &[i64],
) -> Result<(), Error> {
    let documents = documents_with(connection.system(), kind, labels);
    // The two statements are apart, because MariaDB refuses to lock a row that
    // changed since the same statement read something else.
    let documents: Vec<(i64,)> = connection.fetch_all(&documents).await?;
    let documents: Vec<_> = documents.into_iter().map(|(id,)| id).collect();
    let id = || Expr::col(Alias::new("id"));
    let lock = Query::select()
        .expr(id())
        .from(Alias::new(Kind::Document.place().table))
        .and_where(connection.system().id_in_set(id(), &documents))
        .order_by(Alias::new("id"), Order::Asc)
        .lock(LockType::Update)
        .take();
    connection.fetch_all::<(i64,)>(&lock).await?;
    Ok(())
}

/// The search finds documents by the names of their labels.
pub(crate) async fn after_change(
    change: &mut Change<'_>,
    kind: Kind,
    new: &Label,
    old: Option<&Label>,
) -> Result<(), Error> {
    match old {
        Some(old) if old.name != new.name => {
            let documents = documents_with(change.connection.system(), kind, &[old.id]);
            search::update_later(change.connection, documents).await
        }
        _ => Ok(()),
    }
}

/// The documents lose the labels. The database does that by itself, but not
/// the rest.
pub(crate) async fn before_deletion(
    change: &mut Change<'_>,
    kind: Kind,
    labels: &[&Label],
) -> Result<(), Error> {
    let ids: Vec<_> = labels.iter().map(|label| label.id).collect();
    lock_documents(change.connection, kind, &ids).await?;
    let system = change.connection.system();
    for label in labels {
        let changes = match kind {
            Kind::Tag => history::tags(false, &[&label.name]),
            _ => json!({ kind.in_words().replace(' ', "_"): [label.id.to_string(), "None"] }),
        };
        let documents = documents_with(system, kind, &[label.id]);
        history::record_for_all(change, documents, &changes).await?;
    }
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
