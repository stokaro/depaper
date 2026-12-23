//! What a list of documents can be filtered by.
//!
//! A filter sees only what its reader sees. The name of a hidden object finds
//! nothing. The ID of a hidden object works, because the documents show it.

use std::collections::BTreeSet;
use std::ops::{Bound, RangeBounds};

use depaper_database::sea_query::{
    Alias, CaseStatement, Condition, Expr, ExprTrait, Func, IntoTableRef, Query, SelectStatement,
    TableRef,
};
use depaper_database::{Connection, DatePart, FromRow, System, folded};
use serde_json::Value;

use super::Document;
use super::parts::{FIELDS, FILES, NOTES, TAGS, VALUES};
use crate::access::column;
use crate::object::{Filter, TextMatch};
use crate::{Access, Action, Actor, Column, Date, Error, Kind, Right, sharing};

const DOCUMENTS: &str = "depaper_documents";
const TEXTS: &str = "depaper_document_texts";

/// Something else that a document can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Related {
    Correspondent,
    DocumentType,
    StoragePath,
    Owner,
    Tag,
    CustomField,
}

/// A point in time that the server sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOf {
    Import,
    LastChange,
}

/// The difference of a time zone to UTC in seconds, and from which microsecond
/// since 1970 on. The newest one is the first, and the last one also counts for
/// all times before it.
pub type Offsets = Vec<(i64, i32)>;

impl Related {
    /// The table with the pairs, the column of the document in it, and the
    /// column of the other object.
    fn place(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Correspondent => (DOCUMENTS, "id", "correspondent_id"),
            Self::DocumentType => (DOCUMENTS, "id", "document_type_id"),
            Self::StoragePath => (DOCUMENTS, "id", "storage_path_id"),
            Self::Owner => (DOCUMENTS, "id", "owner_id"),
            Self::Tag => (TAGS, "document_id", "tag_id"),
            Self::CustomField => (VALUES, "document_id", "field_id"),
        }
    }

    pub(super) fn kind(self) -> Kind {
        match self {
            Self::Correspondent => Kind::Correspondent,
            Self::DocumentType => Kind::DocumentType,
            Self::StoragePath => Kind::StoragePath,
            Self::Owner => Kind::User,
            Self::Tag => Kind::Tag,
            Self::CustomField => Kind::CustomField,
        }
    }

    /// Whether the table of documents itself has the column.
    fn is_single(self) -> bool {
        self.place().0 == DOCUMENTS
    }

    pub(super) fn id(self) -> Expr {
        let (table, _, id) = self.place();
        column(table, id)
    }

    /// The documents of the pairs with this condition.
    fn pairs(self, condition: Expr) -> SelectStatement {
        let (table, document, _) = self.place();
        Query::select()
            .expr(column(table, document))
            .from(Alias::new(table))
            .and_where(condition)
            .take()
    }

    /// The pairs of these documents, without any columns yet.
    pub(super) fn of(self, mut documents: SelectStatement) -> SelectStatement {
        if self.is_single() {
            return documents.and_where(self.id().is_not_null()).take();
        }
        let (table, document, _) = self.place();
        let documents = documents.expr(id()).take();
        Query::select()
            .from(Alias::new(table))
            .and_where(column(table, document).in_subquery(documents))
            .take()
    }

    /// The condition for a document that has one of the objects.
    pub(super) fn any(self, is_one: Expr) -> Expr {
        match self.is_single() {
            true => is_one,
            false => id().in_subquery(self.pairs(is_one)),
        }
    }

    /// The condition for a document that has none of the objects.
    fn none(self, is_one: Expr) -> Expr {
        if self.is_single() {
            return self.id().is_null().or(is_one.not());
        }
        let (table, document, _) = self.place();
        let of_document = column(table, document).equals((Alias::new(DOCUMENTS), Alias::new("id")));
        Expr::exists(self.pairs(is_one).and_where(of_document).take()).not()
    }
}

fn id() -> Expr {
    Kind::Document.column("id")
}

fn nothing() -> Condition {
    Condition::all().add(Expr::val(1).eq(0))
}

/// The condition for a document whose first file has this property. The first
/// file has the ID of the document.
fn first_file(property: Expr) -> Expr {
    let files = Query::select()
        .expr(column(FILES, "id"))
        .from(Alias::new(FILES))
        .and_where(property)
        .take();
    id().in_subquery(files)
}

/// The condition for a document whose newest file has this text.
fn newest_text(text: &TextMatch) -> Expr {
    let files = Query::select()
        .expr(column(TEXTS, "file_id"))
        .from(Alias::new(TEXTS))
        .and_where(text.condition(column(TEXTS, "content_fold")))
        .take();
    Kind::Document.column("current_file_id").in_subquery(files)
}

/// The condition for a document with an object that has this name, as far as
/// the reader sees it.
fn named(reader: &Actor, related: Related, name: &TextMatch) -> Expr {
    let kind = related.kind();
    let visible = reader
        .visible(kind)
        .expr(kind.column("id"))
        .and_where(name.condition(kind.column("name_fold")))
        .take();
    related.any(related.id().in_subquery(visible))
}

fn within<V: Into<Expr> + Copy>(column: &Expr, range: &(Bound<V>, Bound<V>)) -> Condition {
    let column = || column.clone();
    let start = match range.0 {
        Bound::Included(value) => Some(column().gte(value)),
        Bound::Excluded(value) => Some(column().gt(value)),
        Bound::Unbounded => None,
    };
    let end = match range.1 {
        Bound::Included(value) => Some(column().lte(value)),
        Bound::Excluded(value) => Some(column().lt(value)),
        Bound::Unbounded => None,
    };
    Condition::all().add_option(start).add_option(end)
}

fn bounds<V: Copy>(range: &impl RangeBounds<V>) -> (Bound<V>, Bound<V>) {
    (range.start_bound().cloned(), range.end_bound().cloned())
}

impl TimeOf {
    fn column(self) -> Expr {
        Kind::Document.column(match self {
            Self::Import => "added_at",
            Self::LastChange => "modified_at",
        })
    }
}

impl Document {
    /// The most words of `with_words`. Each one costs time in a large archive.
    pub const MOST_WORDS: usize = 20;

    pub fn with_title(title: TextMatch) -> Filter<Self> {
        Filter::text("title_fold", title)
    }

    /// By the name of the first file at its upload.
    pub fn with_original_name(name: TextMatch) -> Filter<Self> {
        Filter::new(move |_, _| {
            let name = name.condition(column(FILES, "original_name_fold"));
            Condition::all().add(first_file(name))
        })
    }

    /// By the checksum of the first file.
    pub fn with_checksum(checksum: TextMatch) -> Filter<Self> {
        Filter::new(move |_, _| {
            let checksum = checksum.condition(column(FILES, "checksum"));
            Condition::all().add(first_file(checksum))
        })
    }

    /// By a part of the type of the first file, for example `image/`.
    pub fn with_mime_type(part: String) -> Filter<Self> {
        let part = TextMatch::Contains(part);
        Filter::new(move |_, _| {
            let mime_type = Func::lower(column(FILES, "mime_type"));
            let mime_type = part.condition(mime_type.into());
            Condition::all().add(first_file(mime_type))
        })
    }

    /// By the text of the newest version.
    pub fn with_content(text: TextMatch) -> Filter<Self> {
        Filter::new(move |_, _| Condition::all().add(newest_text(&text))).slow()
    }

    /// The text is in the title or in the content.
    pub fn with_title_or_content(text: String) -> Filter<Self> {
        let text = TextMatch::Contains(text);
        let filter = Filter::new(move |_, _| {
            Condition::any()
                .add(text.condition(Kind::Document.column("title_fold")))
                .add(newest_text(&text))
        });
        filter.slow()
    }

    /// Each word is in the title, in the name of the correspondent or in the
    /// content. Spaces and commas separate words, and quotation marks keep them
    /// together. The result is nothing if there are more than `MOST_WORDS`.
    pub fn with_words(text: &str) -> Option<Filter<Self>> {
        let words: Vec<_> = words(text).into_iter().map(TextMatch::Contains).collect();
        if words.len() > Self::MOST_WORDS {
            return None;
        }
        let is_too_long = TextMatch::is_too_long(text);
        let filter = Filter::new(move |reader, _| {
            if is_too_long {
                return nothing();
            }
            let conditions = words.iter().map(|word| {
                Condition::any()
                    .add(word.condition(Kind::Document.column("title_fold")))
                    .add(named(reader, Related::Correspondent, word))
                    .add(word.condition(column(TEXTS, "content_fold")))
            });
            let conditions = conditions.fold(Condition::all(), Condition::add);
            // The database reads each text once, and not again for each word.
            let newest = (Alias::new(DOCUMENTS), Alias::new("current_file_id"));
            let documents = Query::select()
                .expr(id())
                .from(Alias::new(DOCUMENTS))
                .left_join(Alias::new(TEXTS), column(TEXTS, "file_id").equals(newest))
                .cond_where(reader.condition(Access::See, Kind::Document))
                .cond_where(conditions)
                .take();
            Condition::all().add(id().in_subquery(documents))
        });
        Some(filter.slow())
    }

    /// By the name of an object that the reader can see.
    pub fn with_name_of(related: Related, name: TextMatch) -> Filter<Self> {
        Filter::new(move |reader, _| Condition::all().add(named(reader, related, &name)))
    }

    pub fn with_any(related: Related, ids: Vec<i64>) -> Filter<Self> {
        Filter::new(move |_, system| {
            Condition::all().add(related.any(system.id_in_set(related.id(), &ids)))
        })
    }

    pub fn with_all(related: Related, ids: Vec<i64>) -> Filter<Self> {
        let ids: BTreeSet<_> = ids.into_iter().collect();
        let ids: Vec<_> = ids.into_iter().collect();
        Filter::new(move |_, system| {
            let (table, document, _) = related.place();
            let count = ids.len().cast_signed() as i64;
            let documents = related
                .pairs(system.id_in_set(related.id(), &ids))
                .add_group_by([column(table, document)])
                .and_having(related.id().count().eq(count))
                .take();
            Condition::all().add(id().in_subquery(documents))
        })
    }

    pub fn with_none(related: Related, ids: Vec<i64>) -> Filter<Self> {
        let filter = Filter::new(move |_, system| {
            Condition::all().add(related.none(system.id_in_set(related.id(), &ids)))
        });
        match related.is_single() {
            true => filter,
            false => filter.slow(),
        }
    }

    /// Whether a document has any object of this kind at all.
    pub fn has(related: Related, has: bool) -> Filter<Self> {
        Filter::new(move |_, _| {
            let exists = related.id().is_not_null();
            Condition::all().add(match has {
                true => related.any(exists),
                false => related.none(exists),
            })
        })
    }

    /// Whether a document has an inbox tag that the reader can see.
    pub fn is_in_inbox(is_in_inbox: bool) -> Filter<Self> {
        Filter::new(move |reader, _| {
            let inbox = reader
                .visible(Kind::Tag)
                .expr(Kind::Tag.column("id"))
                .and_where(Kind::Tag.column("is_inbox_tag").eq(true))
                .take();
            let is_inbox = Related::Tag.id().in_subquery(inbox);
            Condition::all().add(match is_in_inbox {
                true => Related::Tag.any(is_inbox),
                false => Related::Tag.none(is_inbox),
            })
        })
    }

    pub fn has_serial_number(has: bool) -> Filter<Self> {
        Filter::new(move |_, _| {
            let number = Kind::Document.column("archive_serial_number");
            Condition::all().add(match has {
                true => number.is_not_null(),
                false => number.is_null(),
            })
        })
    }

    pub fn with_serial_number(range: impl RangeBounds<i64>) -> Filter<Self> {
        let range = bounds(&range);
        let number = Kind::Document.column("archive_serial_number");
        Filter::new(move |_, _| within(&number, &range))
    }

    /// By the date of the document.
    pub fn created(range: impl RangeBounds<Date>) -> Filter<Self> {
        let range = bounds(&range);
        Filter::new(move |_, _| within(&Kind::Document.column("created"), &range))
    }

    /// By the month or the day of the date of the document, in every year.
    pub fn created_in(part: DatePart, value: i64) -> Filter<Self> {
        Filter::new(move |_, system| {
            let created = Kind::Document.column("created");
            Condition::all().add(system.date_part(part, created).eq(value))
        })
    }

    /// By a point in time, in microseconds since 1970.
    pub fn at(time: TimeOf, range: impl RangeBounds<i64>) -> Filter<Self> {
        let range = bounds(&range);
        Filter::new(move |_, _| within(&time.column(), &range))
    }

    /// By the month or the day of a point in time, in every year. The offsets
    /// say which date it is in the time zone of the server.
    pub fn at_part(time: TimeOf, part: DatePart, value: i64, offsets: Offsets) -> Filter<Self> {
        Filter::new(move |_, system| {
            let offset = local_offset(&time.column(), &offsets);
            let date = system.date_of(time.column().add(offset));
            Condition::all().add(system.date_part(part, date).eq(value))
        })
    }

    /// Documents of this user that at least one other user or group can see
    /// through a grant.
    pub fn shared_by(user: i64) -> Filter<Self> {
        Filter::new(move |_, _| {
            Condition::all()
                .add(Related::Owner.id().eq(user))
                .add(sharing::is_shared(Kind::Document))
        })
    }

    /// Whether another document that the reader can see has the same first
    /// file. It can be in the trash, as in `Document::duplicates`.
    pub fn has_duplicates(has: bool) -> Filter<Self> {
        let filter = Filter::new(move |reader, system| {
            let duplicates = duplicates(reader);
            Condition::all().add(match (has, system) {
                (true, _) => id().in_subquery(duplicates),
                // PostgreSQL compares each document with each duplicate when
                // the list of `NOT IN` is too long for its memory.
                (false, System::Postgres) => {
                    let found = Alias::new("found");
                    let same = Query::select()
                        .expr(Expr::val(1))
                        .from_subquery(duplicates, found.clone())
                        .and_where(Expr::col((found, Alias::new("id"))).eq(id()))
                        .take();
                    Expr::exists(same).not()
                }
                (false, _) => id().not_in_subquery(duplicates),
            })
        });
        filter.slow()
    }

    /// The text is in the name of a custom field, in its value or in the label
    /// of its choice. Without the permission to view custom fields, only the
    /// values count, because the documents show them.
    pub fn with_field_text(text: String) -> Filter<Self> {
        let filter = Filter::reading(move |reader, connection| {
            Box::pin(with_field_text(reader, connection, text.clone()))
        });
        filter.slow()
    }

    /// What a list is sorted by and what is not in `Document`.
    pub(super) fn values_for_order(reader: &Actor) -> Vec<Column> {
        let name_of = |related: Related| {
            let kind = related.kind();
            let name = reader
                .visible(kind)
                .expr(kind.column("name_sort"))
                .and_where(kind.column("id").eq(related.id()))
                .take();
            Expr::from(name)
        };
        let page_count = Query::select()
            .expr(column(FILES, "page_count"))
            .from(Alias::new(FILES))
            .and_where(column(FILES, "id").eq(Kind::Document.column("current_file_id")))
            .take();
        let note_count = Query::select()
            .expr(column(NOTES, "id").count())
            .from(Alias::new(NOTES))
            .and_where(column(NOTES, "document_id").eq(id()))
            // The others belong to one version.
            .and_where(column(NOTES, "file_id").is_null())
            .take();
        let note_count = match reader.may(Right::To(Action::View, Kind::Note)) {
            true => note_count.into(),
            // Not a number alone, because a number means a column there.
            false => Expr::cust("0 + 0"),
        };
        vec![
            Column::computed("correspondent_name", name_of(Related::Correspondent)),
            Column::computed("document_type_name", name_of(Related::DocumentType)),
            Column::computed("storage_path_name", name_of(Related::StoragePath)),
            Column::computed("page_count", page_count.into()),
            Column::computed("note_count", note_count),
        ]
    }
}

/// The microseconds from UTC to the local time at this point in time.
///
/// All numbers are `i64`. PostgreSQL keeps the types of the first query with
/// the same text, and refuses a later one with other types.
fn local_offset(time: &Expr, offsets: &[(i64, i32)]) -> Expr {
    let micros = |seconds: i32| Expr::val(i64::from(seconds) * 1_000_000);
    let Some((&(_, last), newer)) = offsets.split_last() else {
        return micros(0);
    };
    if newer.is_empty() {
        return micros(last);
    }
    let cases = newer
        .iter()
        .fold(CaseStatement::new(), |cases, &(since, offset)| {
            cases.case(time.clone().gte(since), micros(offset))
        });
    cases.finally(micros(last)).into()
}

/// The IDs of documents whose first file is also the first file of another
/// document that the reader can see.
fn duplicates(reader: &Actor) -> SelectStatement {
    let own = Alias::new("own");
    let other = Alias::new("other");
    let of = |table: &Alias, name: &'static str| Expr::col((table.clone(), Alias::new(name)));
    Query::select()
        .expr(of(&own, "id"))
        .from_as(Alias::new(FILES), own.clone())
        .inner_join(
            renamed(FILES, &other),
            of(&other, "checksum").eq(of(&own, "checksum")),
        )
        // Only first files have the ID of a document.
        .inner_join(Alias::new(DOCUMENTS), id().eq(of(&other, "id")))
        .and_where(of(&own, "id").ne(of(&other, "id")))
        .cond_where(reader.condition(Access::See, Kind::Document))
        .take()
}

fn renamed(table: &'static str, name: &Alias) -> TableRef {
    Alias::new(table).into_table_ref().alias(name.clone())
}

#[derive(FromRow)]
struct FieldRow {
    id: i64,
    name_fold: String,
    data_type: String,
    extra_data: Option<String>,
}

impl FieldRow {
    /// The IDs of the choices whose label has the text.
    fn choices(&self, text: &str) -> Vec<String> {
        let data = self.extra_data.as_deref().unwrap_or("null");
        let data: Value = serde_json::from_str(data).unwrap_or_default();
        let choices = data["select_options"].as_array().into_iter().flatten();
        let found = choices.filter(|choice| {
            let label = choice["label"].as_str();
            label.is_some_and(|label| folded(label).contains(text))
        });
        let ids = found.filter_map(|choice| choice["id"].as_str());
        ids.map(str::to_owned).collect()
    }
}

async fn with_field_text(
    reader: &Actor,
    connection: &mut Connection,
    text: String,
) -> Result<Condition, Error> {
    if TextMatch::is_too_long(&text) || text.contains('\0') {
        return Ok(nothing());
    }
    let system = connection.system();
    let fields = Query::select()
        .columns(["id", "name_fold", "data_type", "extra_data"].map(Alias::new))
        .from(Alias::new(FIELDS))
        .take();
    let fields: Vec<FieldRow> = connection.fetch_all(&fields).await?;
    let wanted = folded(&text);
    let value = |name| column(VALUES, name);
    let of_fields = |is_one: &dyn Fn(&FieldRow) -> bool| {
        let ids = fields.iter().filter(|field| is_one(field));
        let ids: Vec<_> = ids.map(|field| field.id).collect();
        system.id_in_set(value("field_id"), &ids)
    };
    let mut found = Condition::any();
    if reader.may(Right::To(Action::View, Kind::CustomField)) {
        found = found.add(of_fields(&|field| field.name_fold.contains(&wanted)));
        let choices: Vec<_> = fields
            .iter()
            .filter(|field| field.data_type == "select")
            .flat_map(|field| field.choices(&wanted))
            .collect();
        if !choices.is_empty() {
            let is_choice = of_fields(&|field| field.data_type == "select");
            found = found.add(is_choice.and(value("text_value").is_in(choices)));
        }
    }
    let text = TextMatch::Contains(text);
    // The value of a choice is only its ID.
    let is_text = of_fields(&|field| !["select", "monetary"].contains(&&*field.data_type));
    found = found.add(is_text.and(text.condition(value("text_fold"))));
    // An amount after a takeover has only the text as the user wrote it. That
    // text has the number too.
    let is_amount = of_fields(&|field| field.data_type == "monetary");
    let amount = Func::lower(value("text_value"));
    found = found.add(is_amount.and(text.condition(amount.into())));
    let is_number = of_fields(&|field| ["integer", "float"].contains(&&*field.data_type));
    let number = system.number_as_text(value("number_value"));
    found = found
        .add(is_number.and(text.condition(number)))
        .add(text.condition(system.date_as_text(value("date_value"))));
    let documents = Query::select()
        .expr(value("document_id"))
        .from(Alias::new(VALUES))
        .cond_where(found)
        .take();
    Ok(Condition::all().add(id().in_subquery(documents)))
}

/// The words of a search. Quotation marks keep several ones together.
fn words(text: &str) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    for (index, part) in text.split('"').enumerate() {
        match index % 2 {
            0 => words.extend(
                part.split(|c: char| c.is_whitespace() || c == ',')
                    .map(str::to_owned),
            ),
            _ => {
                words.insert(part.trim().to_owned());
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use depaper_database::sea_query::PostgresQueryBuilder;

    use super::*;

    /// A connection to PostgreSQL uses a statement again by its text, with the
    /// types of the first use.
    #[test]
    fn the_same_text_of_a_query_has_values_of_the_same_types() {
        let query = |offsets| {
            let offset = local_offset(&Expr::val(5_i64), offsets);
            let (text, values) = Query::select().expr(offset).build(PostgresQueryBuilder);
            let types: Vec<_> = values.iter().map(std::mem::discriminant).collect();
            (text, types)
        };
        assert_eq!(query(&[]), query(&[(0, 3600)]));
    }

    #[test]
    fn quotation_marks_keep_words_together() {
        let words = |text| words(text).into_iter().collect::<Vec<_>>();
        assert_eq!(words("  one two,one "), ["one", "two"]);
        assert_eq!(words(r#"a "b c" d"#), ["a", "b c", "d"]);
        assert_eq!(words(r#"a "b c"#), ["a", "b c"]);
        assert!(words(r#" , "" "#).is_empty());
    }
}
