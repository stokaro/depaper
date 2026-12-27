//! Queries for the values of custom fields, as clients write them in the filter
//! `custom_field_query`: a condition such as `["Due", "gte", "2026-12-26"]`, or several
//! ones with AND, OR and NOT.
//!
//! [`FieldQuery::read`] checks the form without the database. The type of a field decides
//! which operators and values are right, so the rest is checked when the filter runs.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, CaseStatement, Condition, Expr, ExprTrait, Func, Query};
use depaper_database::{Connection, DatePart, System, folded, sort_key};
use depaper_texts::Text;
use jiff::Span;
use serde_json::Value;

use super::Document;
use super::custom_field::{Definition, LINKS, date, read_fields};
use super::parts::{FIELDS, VALUES};
use crate::access::column;
use crate::custom_field::DataType;
use crate::object::{FieldValues, Filter, TextMatch};
use crate::{Action, Actor, Date, Error, Kind, Problems, Right, access};

/// Each level is a part of the statement, and a condition is the last one.
const DEEPEST: usize = 10;
/// Each condition is a search of its own, and so is each list of links in `in`. With
/// hundreds of them, MariaDB needs gigabytes of memory.
const MOST: usize = 20;
/// In the whole query. Each value can be a parameter of the statement.
const MOST_VALUES: usize = 1000;

/// The form is right. Nobody has checked yet whether the fields exist.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldQuery(Node);

#[derive(Clone, Debug, PartialEq)]
enum Node {
    All(Vec<Node>),
    Any(Vec<Node>),
    Not(Box<Node>),
    One(Box<Question>),
}

/// `[field, operator, value]`
#[derive(Clone, Debug, PartialEq)]
struct Question {
    path: Vec<usize>,
    field: FieldName,
    operator: String,
    value: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FieldName {
    Id(i64),
    Name(String),
}

/// What is wrong with a query. The path leads to the wrong part: the position in the
/// outer list, then the one in the list there, and so on.
#[derive(Debug, PartialEq, Eq)]
pub struct QueryProblem {
    pub path: Vec<usize>,
    pub message: Text,
}

type Checked<T> = Result<T, QueryProblem>;

impl FieldQuery {
    /// Reads the text of a client.
    ///
    /// # Errors
    ///
    /// The text is not JSON, or not the form of a query.
    pub fn read(text: &str) -> Checked<Self> {
        let value = serde_json::from_str(text).map_err(|_| QueryProblem {
            path: Vec::new(),
            message: Text::NoJson,
        })?;
        let mut reader = Reader::default();
        reader.node(value).map(Self)
    }

    /// The condition for a document. This also checks what needs the fields: whether they
    /// exist for this reader, and whether the operators and values fit their types.
    pub(crate) async fn condition(
        &self,
        reader: &Actor,
        connection: &mut Connection,
        today: Date,
    ) -> Result<Condition, Error> {
        let context = Context {
            fields: &self.fields(reader, connection).await?,
            system: connection.system(),
            today,
            sees_fields: sees_fields(reader),
            searches: Cell::new(self.questions().len()),
            values: Cell::new(0),
        };
        Ok(context.condition(&self.0)?)
    }

    fn questions(&self) -> Vec<&Question> {
        let (mut found, mut left) = (Vec::new(), vec![&self.0]);
        while let Some(node) = left.pop() {
            match node {
                Node::All(nodes) | Node::Any(nodes) => left.extend(nodes),
                Node::Not(node) => left.push(node),
                Node::One(question) => found.push(&**question),
            }
        }
        found
    }

    /// The fields of the query by their IDs. A reader who cannot see custom fields can use
    /// only their IDs, because the documents show these.
    async fn fields(
        &self,
        reader: &Actor,
        connection: &mut Connection,
    ) -> Result<BTreeMap<i64, Definition>, Error> {
        let (mut ids, mut names) = (BTreeSet::new(), BTreeSet::new());
        for question in self.questions() {
            match &question.field {
                FieldName::Id(id) => _ = ids.insert(*id),
                // No field has such a name, and PostgreSQL refuses the character 0.
                FieldName::Name(name) if name.contains('\0') || TextMatch::is_too_long(name) => {}
                FieldName::Name(name) => _ = names.insert(folded(name)),
            }
        }
        if !names.is_empty() && sees_fields(reader) {
            let named = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(FIELDS))
                .and_where(Expr::col(Alias::new("name_fold")).is_in(names))
                .take();
            let named: Vec<(i64,)> = connection.fetch_all(&named).await?;
            ids.extend(named.into_iter().map(|(id,)| id));
        }
        let ids: Vec<_> = ids.into_iter().collect();
        visible_fields(connection, reader, &ids).await
    }
}

/// A document reveals the IDs of its fields. A query must reveal no others.
async fn visible_fields(
    connection: &mut Connection,
    reader: &Actor,
    ids: &[i64],
) -> Result<BTreeMap<i64, Definition>, Error> {
    if sees_fields(reader) || ids.is_empty() {
        return read_fields(connection, ids).await;
    }
    let documents = reader
        .visible(Kind::Document)
        .expr(Kind::Document.column("id"))
        .take();
    let used = Query::select()
        .distinct()
        .expr(column(VALUES, "field_id"))
        .from(Alias::new(VALUES))
        .and_where(
            connection
                .system()
                .id_in_set(column(VALUES, "field_id"), ids),
        )
        .and_where(column(VALUES, "document_id").in_subquery(documents))
        .take();
    let visible: Vec<(i64,)> = connection.fetch_all(&used).await?;
    let ids: Vec<_> = visible.into_iter().map(|(id,)| id).collect();
    read_fields(connection, &ids).await
}

fn sees_fields(reader: &Actor) -> bool {
    reader.may(Right::To(Action::View, Kind::CustomField))
}

/// Reads the form, and knows its place in the query.
#[derive(Default)]
struct Reader {
    path: Vec<usize>,
    levels: usize,
    questions: usize,
}

impl Reader {
    fn wrong<T>(&self, message: Text) -> Checked<T> {
        Err(QueryProblem {
            path: self.path.clone(),
            message,
        })
    }

    /// Reads the part at this position.
    fn at<T>(&mut self, position: usize, read: impl FnOnce(&mut Self) -> Checked<T>) -> Checked<T> {
        self.path.push(position);
        let part = read(self)?;
        self.path.pop();
        Ok(part)
    }

    fn node(&mut self, value: Value) -> Checked<Node> {
        if self.levels == DEEPEST {
            return self.wrong(Text::QueryTooDeep { levels: DEEPEST });
        }
        let Value::Array(parts) = value else {
            return self.wrong(Text::NoFieldQuery);
        };
        self.levels += 1;
        let node = match <[Value; 2]>::try_from(parts) {
            Ok([word, value]) => self.combined(&word, value),
            Err(parts) => match <[Value; 3]>::try_from(parts) {
                Ok(parts) => self.question(parts),
                Err(_) => self.wrong(Text::NoFieldQuery),
            },
        };
        self.levels -= 1;
        node
    }

    fn combined(&mut self, word: &Value, value: Value) -> Checked<Node> {
        let word = word.as_str().map(str::to_ascii_uppercase);
        let combine = match word.as_deref() {
            Some("NOT") => {
                let node = self.at(1, |reader| reader.node(value))?;
                return Ok(Node::Not(Box::new(node)));
            }
            Some("AND") => Node::All,
            Some("OR") => Node::Any,
            _ => return self.at(0, |reader| reader.wrong(Text::NoLogicalWord)),
        };
        self.at(1, |reader| {
            let Some(nodes) = value.as_array().filter(|nodes| !nodes.is_empty()) else {
                return reader.wrong(Text::NoQueries);
            };
            let nodes = nodes.iter().enumerate();
            let nodes = nodes
                .map(|(position, node)| reader.at(position, |reader| reader.node(node.clone())));
            nodes.collect::<Checked<_>>().map(combine)
        })
    }

    fn question(&mut self, [field, operator, value]: [Value; 3]) -> Checked<Node> {
        self.questions += 1;
        if self.questions > MOST {
            return self.wrong(Text::TooManyConditions { conditions: MOST });
        }
        let field = match field {
            Value::Number(id) if id.is_i64() => id.as_i64().map(FieldName::Id),
            Value::String(name) => Some(FieldName::Name(name)),
            _ => None,
        };
        let Some(field) = field else {
            return self.at(0, |reader| reader.wrong(Text::NoFieldOfQuery));
        };
        let Value::String(operator) = operator else {
            return self.at(1, |reader| reader.wrong(Text::NoText));
        };
        Ok(Node::One(Box::new(Question {
            path: self.path.clone(),
            field,
            operator,
            value,
        })))
    }
}

/// How a condition compares the value of a field.
#[derive(Clone, Copy)]
enum Operator {
    /// Whether the document has the field.
    Exists,
    /// Whether the field has no value.
    IsNull,
    Exact,
    In,
    Part(fn(String) -> TextMatch),
    Greater,
    AtLeast,
    Less,
    AtMost,
    Range,
    /// All of these documents are linked.
    Contains,
}

impl Operator {
    /// For a date, a part of it can be in front: `year__exact`.
    fn of(name: &str, data_type: Option<DataType>) -> Option<(Option<DatePart>, Self)> {
        use DataType::{Date, DocumentLink, Float, Integer, LongText, Monetary, String, Url};
        let (part, name) = match name.rsplit_once("__") {
            Some((part, name)) if data_type == Some(Date) => (Some(part_named(part)?), name),
            _ => (None, name),
        };
        let has_text = matches!(data_type, Some(String | LongText | Url | Monetary));
        let has_order = matches!(data_type, Some(Integer | Float | Date | Monetary));
        let operator = match name {
            // Each document with the field has all parts of its date, or none.
            "exists" if part.is_none() => Self::Exists,
            "isnull" => Self::IsNull,
            "exact" => Self::Exact,
            "in" => Self::In,
            "icontains" if has_text => Self::Part(TextMatch::Contains),
            "istartswith" if has_text => Self::Part(TextMatch::StartsWith),
            "iendswith" if has_text => Self::Part(TextMatch::EndsWith),
            "gt" if has_order => Self::Greater,
            "gte" if has_order => Self::AtLeast,
            "lt" if has_order => Self::Less,
            "lte" if has_order => Self::AtMost,
            "range" if has_order => Self::Range,
            "contains" if data_type == Some(DocumentLink) => Self::Contains,
            _ => return None,
        };
        Some((part, operator))
    }
}

fn part_named(name: &str) -> Option<DatePart> {
    Some(match name {
        "year" => DatePart::Year,
        "iso_year" => DatePart::IsoYear,
        "quarter" => DatePart::Quarter,
        "month" => DatePart::Month,
        "week" => DatePart::IsoWeek,
        "day" => DatePart::Day,
        "week_day" => DatePart::Weekday,
        "iso_week_day" => DatePart::IsoWeekday,
        _ => return None,
    })
}

/// What the values of a query mean on this system and this day.
struct Context<'a> {
    fields: &'a BTreeMap<i64, Definition>,
    system: System,
    today: Date,
    sees_fields: bool,
    /// How many searches and values the query has so far.
    searches: Cell<usize>,
    values: Cell<usize>,
}

impl Context<'_> {
    fn count_values(&self, more: usize) -> Result<(), Text> {
        self.values.set(self.values.get() + more);
        match self.values.get() > MOST_VALUES {
            true => Err(Text::TooManyValues {
                values: MOST_VALUES,
            }),
            false => Ok(()),
        }
    }

    fn count_searches(&self, more: usize) -> Result<(), Text> {
        self.searches.set(self.searches.get() + more);
        match self.searches.get() > MOST {
            true => Err(Text::TooManyConditions { conditions: MOST }),
            false => Ok(()),
        }
    }

    fn condition(&self, node: &Node) -> Checked<Condition> {
        let add = |all: Condition, nodes: &[Node]| {
            let mut nodes = nodes.iter();
            nodes.try_fold(all, |all, node| Ok(all.add(self.condition(node)?)))
        };
        match node {
            Node::All(nodes) => add(Condition::all(), nodes),
            Node::Any(nodes) => add(Condition::any(), nodes),
            Node::Not(node) => Ok(self.condition(node)?.not()),
            Node::One(question) => Ok(Condition::all().add(self.question(question)?)),
        }
    }

    /// The condition for the document, true or false for each one.
    fn question(&self, question: &Question) -> Checked<Expr> {
        let wrong = |place: &[usize], message| QueryProblem {
            path: [&question.path, place].concat(),
            message,
        };
        let field = match &question.field {
            FieldName::Id(id) => self.fields.get(id),
            FieldName::Name(_) if !self.sees_fields => None,
            FieldName::Name(name) => self.fields.values().find(|field| field.name == *name),
        };
        let field = field.ok_or_else(|| wrong(&[0], Text::NoFieldOfQuery))?;
        let operator = Operator::of(&question.operator, field.data_type);
        let (part, operator) = operator.ok_or_else(|| {
            let kind = field.kind();
            wrong(&[1], Text::NoOperatorOfField { kind })
        })?;
        let value = &question.value;
        let of_value = |message| wrong(&[2], message);
        let one = || self.value(field, part, value).map_err(of_value);
        let all = || {
            let values = value.as_array().ok_or_else(|| of_value(Text::NoList))?;
            self.count_values(values.len()).map_err(of_value)?;
            if field.data_type == Some(DataType::DocumentLink) {
                // The first one is the condition itself.
                let more = values.len().saturating_sub(1);
                self.count_searches(more).map_err(of_value)?;
            }
            let values = values.iter().enumerate();
            let values = values.map(|(position, value)| {
                let read = self.value(field, part, value);
                read.map_err(|message| wrong(&[2, position], message))
            });
            values.collect::<Checked<Vec<_>>>()
        };

        let is_with = |values: Vec<Wanted>| self.is_one_of(field, part, values);
        let stored = stored(self.system, field.data_type, part);
        let compared = match operator {
            Operator::Exists => {
                let exists = boolean(value).map_err(of_value)?;
                let has_field = with_value(field.id, None);
                return Ok(if exists { has_field } else { has_field.not() });
            }
            Operator::IsNull => column(VALUES, "is_empty").eq(boolean(value).map_err(of_value)?),
            Operator::Exact => return Ok(is_with(vec![one()?])),
            Operator::In => match all()? {
                values if values.is_empty() => return Err(of_value(Text::FieldEmpty)),
                values => return Ok(is_with(values)),
            },
            Operator::Part(make) => {
                let text = make(text(value).map_err(of_value)?);
                match field.data_type {
                    // It has only letters of ASCII.
                    Some(DataType::Monetary) => {
                        text.condition(Func::lower(column(VALUES, "text_value")).into())
                    }
                    _ => text.condition(column(VALUES, "text_fold")),
                }
            }
            Operator::Greater => stored.gt(one()?.single()),
            Operator::AtLeast => stored.gte(one()?.single()),
            Operator::Less => stored.lt(one()?.single()),
            Operator::AtMost => stored.lte(one()?.single()),
            Operator::Range => match <[Wanted; 2]>::try_from(all()?) {
                Ok([first, last]) => stored.between(first.single(), last.single()),
                Err(_) => return Err(of_value(Text::NoRange)),
            },
            Operator::Contains => {
                let documents = documents(value).map_err(|(place, message)| {
                    let place: Vec<_> = [2].into_iter().chain(place).collect();
                    wrong(&place, message)
                })?;
                self.count_values(documents.len()).map_err(of_value)?;
                match documents.is_empty() {
                    true => column(VALUES, "is_empty").eq(false),
                    false => return Ok(self.with_links(field.id, &documents)),
                }
            }
        };
        Ok(with_value(field.id, Some(compared)))
    }

    /// Reads one value in the way of the field.
    fn value(
        &self,
        field: &Definition,
        part: Option<DatePart>,
        value: &Value,
    ) -> Result<Wanted, Text> {
        if value.is_null() {
            return Err(Text::FieldNull);
        }
        if part.is_some() {
            return Ok(Wanted::Value(whole(value)?.into()));
        }
        Ok(match field.data_type {
            None | Some(DataType::String | DataType::LongText | DataType::Url) => {
                match text(value)? {
                    // PostgreSQL refuses it, and no value has it.
                    text if text.contains('\0') => Wanted::Nothing,
                    text => Wanted::Value(text.into()),
                }
            }
            Some(DataType::Select) => {
                let text = text(value)?;
                match field.choice_named(&text, self.sees_fields) {
                    Some(id) => Wanted::Value(id.into()),
                    None => Wanted::Nothing,
                }
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "the numbers of fields have 32 bits"
            )]
            Some(DataType::Integer) => Wanted::Value((whole(value)? as f64).into()),
            Some(DataType::Float) => Wanted::Value(number(value)?.into()),
            Some(DataType::Monetary) => Wanted::Value(amount(value)?.into()),
            Some(DataType::Boolean) => Wanted::Value(boolean(value)?.into()),
            Some(DataType::Date) => {
                let day = value.as_str().and_then(|text| {
                    let text = text.trim();
                    date(text).or_else(|| relative(text, self.today))
                });
                Wanted::Value(day.ok_or(Text::NoDateOfQuery)?.into())
            }
            Some(DataType::DocumentLink) => {
                let documents = documents(value).map_err(|(_, message)| message)?;
                self.count_values(documents.len())?;
                Wanted::Links(documents)
            }
        })
    }

    fn is_one_of(&self, field: &Definition, part: Option<DatePart>, wanted: Vec<Wanted>) -> Expr {
        let (mut values, mut found) = (Vec::new(), Vec::new());
        for wanted in wanted {
            match wanted {
                Wanted::Nothing => {}
                Wanted::Value(value) => values.push(value),
                Wanted::Links(links) => found.push(self.with_exact_links(field.id, &links)),
            }
        }
        if !values.is_empty() {
            let stored = stored(self.system, field.data_type, part);
            found.push(with_value(field.id, Some(stored.is_in(values))));
        }
        let found = found.into_iter().reduce(ExprTrait::or);
        found.unwrap_or_else(|| Expr::val(1).eq(0))
    }

    /// The document links to all of these.
    fn with_links(&self, field: i64, links: &BTreeSet<i64>) -> Expr {
        let ids: Vec<_> = links.iter().copied().collect();
        let linked = column(LINKS, "linked_document_id");
        let found = Query::select()
            .expr(column(LINKS, "document_id"))
            .from(Alias::new(LINKS))
            .and_where(column(LINKS, "field_id").eq(field))
            .and_where(self.system.id_in_set(linked.clone(), &ids))
            .add_group_by([column(LINKS, "document_id")])
            .and_having(linked.count().eq(ids.len() as i64))
            .take();
        Kind::Document.column("id").in_subquery(found)
    }

    /// The document links to these and to no other one.
    fn with_exact_links(&self, field: i64, links: &BTreeSet<i64>) -> Expr {
        let ids: Vec<_> = links.iter().copied().collect();
        let mut others = Query::select()
            .expr(column(LINKS, "document_id"))
            .from(Alias::new(LINKS))
            .and_where(column(LINKS, "field_id").eq(field))
            .take();
        let has_all = match ids.is_empty() {
            true => with_value(field, Some(column(VALUES, "is_empty").eq(false))),
            false => {
                let linked = column(LINKS, "linked_document_id");
                others.and_where(self.system.id_in_set(linked, &ids).not());
                self.with_links(field, links)
            }
        };
        has_all.and(Kind::Document.column("id").in_subquery(others).not())
    }
}

/// What a value of the query is in the table.
enum Wanted {
    Value(Expr),
    Links(BTreeSet<i64>),
    /// No document can have it.
    Nothing,
}

impl Wanted {
    /// For the types whose values have an order.
    fn single(self) -> Expr {
        match self {
            Self::Value(value) => value,
            Self::Links(_) | Self::Nothing => Expr::null(),
        }
    }
}

/// The documents with this field, and with such a value.
fn with_value(field: i64, value: Option<Expr>) -> Expr {
    let documents = Query::select()
        .expr(column(VALUES, "document_id"))
        .from(Alias::new(VALUES))
        .and_where(column(VALUES, "field_id").eq(field))
        .and_where_option(value)
        .take();
    Kind::Document.column("id").in_subquery(documents)
}

/// The value of a field in the table.
fn stored(system: System, data_type: Option<DataType>, part: Option<DatePart>) -> Expr {
    let value = |name| column(VALUES, name);
    match (data_type, part) {
        (Some(DataType::Date), Some(part)) => system.date_part(part, value("date_value")),
        (Some(DataType::Date), None) => value("date_value"),
        (Some(DataType::Boolean), _) => value("boolean_value"),
        // Amounts are compared by their number, whatever currency they have.
        (Some(DataType::Integer | DataType::Float | DataType::Monetary), _) => {
            value("number_value")
        }
        _ => value("text_value"),
    }
}

/// Spaces around a text do not count. A number is a text too.
fn text(value: &Value) -> Result<String, Text> {
    match value {
        Value::Null => Err(Text::FieldNull),
        Value::String(text) => Ok(text.trim().to_owned()),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(Text::NoText),
    }
}

fn boolean(value: &Value) -> Result<bool, Text> {
    let word = match value {
        Value::Null => return Err(Text::FieldNull),
        Value::Bool(value) => return Ok(*value),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_ascii_lowercase(),
        _ => return Err(Text::NoBoolean),
    };
    match &*word {
        "true" | "t" | "yes" | "y" | "on" | "1" | "1.0" => Ok(true),
        "false" | "f" | "no" | "n" | "off" | "0" | "0.0" => Ok(false),
        _ => Err(Text::NoBoolean),
    }
}

fn number(value: &Value) -> Result<f64, Text> {
    let number = match value {
        Value::Null => return Err(Text::FieldNull),
        Value::String(text) => text.trim().parse().ok(),
        value => value.as_f64(),
    };
    let number = number.filter(|number: &f64| number.is_finite());
    number.ok_or(Text::NoNumber)
}

/// A client can write 3 as 3.0, and as a text.
fn whole(value: &Value) -> Result<i64, Text> {
    /// All whole numbers up to this one are exact.
    const LARGEST: f64 = 9_007_199_254_740_992.0;
    let number = number(value).map_err(|problem| match problem {
        Text::NoNumber => Text::NoWholeNumber,
        problem => problem,
    })?;
    match number.fract() == 0.0 && number.abs() <= LARGEST {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "it is a whole number in the range"
        )]
        true => Ok(number as i64),
        false => Err(Text::NoWholeNumber),
    }
}

/// The currency is allowed, and does not matter.
fn amount(value: &Value) -> Result<f64, Text> {
    let Value::String(text) = value else {
        return number(value);
    };
    let text = text.trim();
    let start = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    number(&Value::from(match start {
        3 => &text[3..],
        _ => text,
    }))
}

/// The IDs in a list. The place is the position of a wrong one.
fn documents(value: &Value) -> Result<BTreeSet<i64>, (Option<usize>, Text)> {
    let list = match value {
        Value::Null => return Err((None, Text::FieldNull)),
        value => value.as_array().ok_or((None, Text::NoList))?,
    };
    let ids = list.iter().enumerate();
    ids.map(|(position, id)| whole(id).map_err(|problem| (Some(position), problem)))
        .collect()
}

/// A day that is given by its distance from today: `yesterday`, `-1 week`, `in 30 days`,
/// `1 month ago`.
fn relative(text: &str, today: Date) -> Option<Date> {
    let text = text.to_ascii_lowercase();
    let words: Vec<_> = text.split_whitespace().collect();
    let (count, unit) = match *words {
        ["today" | "now"] => (0, "day"),
        ["tomorrow"] => (1, "day"),
        ["yesterday"] => (-1, "day"),
        ["next", unit] => (1, unit),
        ["last", unit] => (-1, unit),
        ["in", count, unit] => (digits(count)?, unit),
        [count, unit, "ago"] => (-digits(count)?, unit),
        [sign @ ("+" | "-"), count, unit] => (signed(sign, count)?, unit),
        [count, unit] => (signed(count.get(..1)?, &count[1..])?, unit),
        // Without a space, as in the search: `-7days`
        [amount] => {
            let end = 1 + amount.get(1..)?.find(|sign: char| !sign.is_ascii_digit())?;
            let (count, unit) = amount.split_at(end);
            (signed(&count[..1], &count[1..])?, unit)
        }
        _ => return None,
    };
    let span = match unit.strip_suffix('s').unwrap_or(unit) {
        "day" => Span::new().try_days(count),
        "week" => Span::new().try_weeks(count),
        "month" => Span::new().try_months(count),
        "year" => Span::new().try_years(count),
        _ => return None,
    };
    let (month, day) = (u8::from(today.month()), today.day());
    let today = jiff::civil::Date::new(
        i16::try_from(today.year()).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    );
    // The month can be shorter, and then its last day counts.
    let moved = today.ok()?.checked_add(span.ok()?).ok()?;
    date(&moved.to_string())
}

fn digits(text: &str) -> Option<i64> {
    let is_number = !text.is_empty() && text.bytes().all(|sign| sign.is_ascii_digit());
    is_number.then(|| text.parse().ok())?
}

fn signed(sign: &str, count: &str) -> Option<i64> {
    match sign {
        "-" => Some(-digits(count)?),
        "+" => digits(count),
        _ => None,
    }
}

impl Document {
    /// The documents that a query finds by the values of their custom fields. `today` is
    /// the day where the server is, for dates such as `-1 week`.
    pub fn with_field_values(query: FieldQuery, today: Date) -> Filter<Self> {
        let filter = Filter::reading(move |reader, connection| {
            let query = query.clone();
            Box::pin(async move { query.condition(reader, connection, today).await })
        });
        filter.slow()
    }
}

/// What a list of documents is sorted by if it is sorted by this field.
pub(super) async fn order_values(
    connection: &mut Connection,
    reader: &Actor,
    id: i64,
) -> Result<FieldValues, Error> {
    let fields = visible_fields(connection, reader, &[id]).await?;
    let Some(field) = fields.get(&id) else {
        let problem = access::unknown(Kind::CustomField, id);
        return Err(Problems::one("ordering", problem).into());
    };
    let value = match field.data_type {
        Some(DataType::Select) => {
            let mut choices = field.choices.clone();
            // The documents show the IDs to everybody, and not the names.
            match sees_fields(reader) {
                true => choices.sort_by_cached_key(|(_, name)| sort_key(name)),
                false => choices.sort(),
            }
            let place = CaseStatement::new().finally(Expr::null());
            let places = (0_i64..).zip(choices);
            let place = places.fold(place, |place, (number, (id, _))| {
                place.case(column(VALUES, "text_value").eq(id), number)
            });
            place.into()
        }
        // They have no order.
        Some(DataType::DocumentLink) => Expr::null(),
        None | Some(DataType::String | DataType::LongText | DataType::Url) => {
            column(VALUES, "text_sort")
        }
        data_type => stored(connection.system(), data_type, None),
    };
    let value = Query::select()
        .expr(value)
        .from(Alias::new(VALUES))
        .and_where(column(VALUES, "document_id").eq(Kind::Document.column("id")))
        .and_where(column(VALUES, "field_id").eq(id))
        .take();
    Ok(FieldValues {
        value: value.into(),
        has_field: with_value(id, None),
    })
}
