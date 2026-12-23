//! The values of custom fields: which ones a type allows, and how the tables
//! have them.

use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query};
use depaper_database::{Connection, folded_value};
use serde_json::{Value, json};

use super::CustomValue;
use crate::history::{CREATE, UPDATE};
use crate::object::Change;
use crate::{Date, Error, Kind, Month, history, now, search};

const VALUES: &str = "depaper_custom_field_values";
const LINKS: &str = "depaper_document_links";

const LONGEST_TEXT: usize = 128;

/// A field with what the check of a value needs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CustomField {
    pub id: i64,
    pub name: String,
    data_type: String,
    /// The IDs and the names of the choices.
    choices: Vec<(String, String)>,
}

/// Reads the fields with these IDs. A field that does not exist is missing in
/// the result.
pub(crate) async fn read_fields(
    connection: &mut Connection,
    ids: &[i64],
) -> Result<BTreeMap<i64, CustomField>, Error> {
    let these = connection
        .system()
        .id_in_set(Kind::CustomField.column("id"), ids);
    let rows = Query::select()
        .columns(["id", "name", "data_type", "extra_data"].map(Alias::new))
        .from(Alias::new(Kind::CustomField.place().table))
        .and_where(these)
        .take();
    let rows: Vec<(i64, String, String, Option<String>)> = connection.fetch_all(&rows).await?;
    let fields = rows.into_iter().map(|(id, name, data_type, extra)| {
        let extra: Value = extra
            .and_then(|extra| serde_json::from_str(&extra).ok())
            .unwrap_or_default();
        let options = extra["select_options"].as_array().into_iter().flatten();
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let field = CustomField {
            id,
            name,
            data_type,
            choices: options
                .map(|option| (text(&option["id"]), text(&option["label"])))
                .collect(),
        };
        (id, field)
    });
    Ok(fields.collect())
}

impl CustomField {
    /// Reads a value in the form of the API. Null means that the field has no
    /// value, and every type allows it. The error is a sentence for the user.
    /// Whether linked documents exist is the business of the caller.
    pub fn read(&self, value: &Value) -> Result<Option<CustomValue>, String> {
        if value.is_null() {
            return Ok(None);
        }
        let read = match &*self.data_type {
            "string" => value
                .as_str()
                .filter(|text| text.chars().count() <= LONGEST_TEXT)
                .map(text),
            "longtext" => value.as_str().map(text),
            "url" => value.as_str().filter(|link| is_link(link)).map(text),
            "date" => value.as_str().and_then(date).map(CustomValue::Date),
            "boolean" => boolean(value).map(CustomValue::Boolean),
            "integer" => integer(value).map(CustomValue::Integer),
            "float" => number(value).map(CustomValue::Number),
            "monetary" => amount(value).map(CustomValue::Text),
            "select" => value
                .as_str()
                .filter(|id| self.choice(id).is_some())
                .map(text),
            "documentlink" => documents(value).map(CustomValue::Documents),
            _ => None,
        };
        read.map(Some).ok_or_else(|| {
            let expected = match &*self.data_type {
                "string" => "a text with at most 128 characters",
                "longtext" => "a text",
                "url" => "a link with a scheme, such as https://example.test/",
                "date" => "a date in the form YYYY-MM-DD",
                "boolean" => "true or false",
                "integer" => "a whole number from -2147483648 to 2147483647",
                "float" => "a number",
                "monetary" => "an amount such as 11.10 or EUR11.10",
                "select" => "the ID of one of its choices",
                "documentlink" => "a list of different document IDs",
                _ => "a value of another type",
            };
            format!("The field {} needs {expected}.", self.id)
        })
    }

    fn choice(&self, id: &str) -> Option<&str> {
        let choice = self.choices.iter().find(|(known, _)| known == id);
        choice.map(|(_, label)| &**label)
    }

    /// The value in the history, which shows the name of a choice.
    fn in_words(&self, value: Option<&CustomValue>) -> String {
        match value {
            None => "None".into(),
            Some(CustomValue::Text(id)) if self.data_type == "select" => {
                self.choice(id).unwrap_or(id).into()
            }
            Some(CustomValue::Text(text)) => text.clone(),
            Some(CustomValue::Date(date)) => date.to_string(),
            Some(CustomValue::Boolean(true)) => "True".into(),
            Some(CustomValue::Boolean(false)) => "False".into(),
            Some(CustomValue::Integer(number)) => number.to_string(),
            Some(CustomValue::Number(number)) => number.to_string(),
            Some(CustomValue::Documents(ids)) => json!(ids).to_string(),
        }
    }
}

impl CustomValue {
    /// The value in the form of the API. [`CustomField::read`] reads it again.
    pub fn json(&self) -> Value {
        match self {
            Self::Text(text) => text.as_str().into(),
            Self::Date(date) => date.to_string().into(),
            Self::Boolean(value) => (*value).into(),
            Self::Integer(number) => (*number).into(),
            Self::Number(number) => (*number).into(),
            Self::Documents(ids) => ids.as_slice().into(),
        }
    }
}

fn text(text: &str) -> CustomValue {
    CustomValue::Text(text.into())
}

/// A link has a scheme, and a host or a path behind it. No text at all is
/// possible too.
fn is_link(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|sign| sign.is_ascii_alphanumeric() || b"+-.".contains(&sign));
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    is_scheme && !rest.is_empty() && !text.contains(|sign: char| sign.is_control())
}

/// The day and the month can have one digit.
pub(crate) fn date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let mut next = |lengths: std::ops::RangeInclusive<usize>| {
        let part = parts.next()?;
        let is_number = part.bytes().all(|digit| digit.is_ascii_digit());
        (is_number && lengths.contains(&part.len()))
            .then(|| part.parse::<u16>().ok())
            .flatten()
    };
    let (year, month, day) = (next(4..=4)?, next(1..=2)?, next(1..=2)?);
    if parts.next().is_some() || year == 0 {
        return None;
    }
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(year.into(), month, u8::try_from(day).ok()?).ok()
}

fn boolean(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::String(text) => match &**text {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn integer(value: &Value) -> Option<i64> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        // A client can write 3 as 3.0.
        Value::Number(number) => number.as_i64().or_else(|| {
            let number = number.as_f64().filter(|number| number.fract() == 0.0)?;
            #[expect(clippy::cast_possible_truncation, reason = "the check follows")]
            let whole = number as i64;
            Some(whole)
        }),
        _ => None,
    };
    number.filter(|number| i32::try_from(*number).is_ok())
}

fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        value => value.as_f64(),
    };
    number.filter(|number: &f64| number.is_finite())
}

/// The amount as the client wrote it, with a currency or without one.
fn amount(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) if text.is_empty() => return Some(String::new()),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    amount_in(&text)?;
    Some(text)
}

/// The number of an amount. A plain one has at most ten digits before the
/// point, and one with a currency has always one or two behind it.
fn amount_in(text: &str) -> Option<f64> {
    let has_currency = text.len() > 3 && text.bytes().take(3).all(|sign| sign.is_ascii_uppercase());
    let number = if has_currency { &text[3..] } else { text };
    let digits = number.strip_prefix('-').unwrap_or(number);
    let (whole, cents) = match digits.split_once('.') {
        Some((whole, cents)) => (whole, Some(cents)),
        None => (digits, None),
    };
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|sign| sign.is_ascii_digit());
    let has_right_cents = match cents {
        Some(cents) => is_number(cents) && cents.len() <= 2,
        None => !has_currency,
    };
    let is_short = has_currency || whole.len() <= 10;
    (is_number(whole) && has_right_cents && is_short).then(|| number.parse().ok())?
}

/// The IDs can be texts, because forms have them as texts.
fn documents(value: &Value) -> Option<Vec<i64>> {
    let mut ids = Vec::new();
    for id in value.as_array()? {
        let id = id.as_i64().or_else(|| id.as_str()?.parse().ok())?;
        if ids.contains(&id) {
            return None;
        }
        ids.push(id);
    }
    Some(ids)
}

/// Gives a document that has none of these fields their values, in this order.
/// A linked document gets a link back.
pub(super) async fn add_values(
    change: &mut Change<'_>,
    document: i64,
    fields: &[(CustomField, Option<CustomValue>)],
) -> Result<(), Error> {
    for (position, (field, value)) in fields.iter().enumerate() {
        // The time keeps the order of the fields.
        let added_at = now() + i64::try_from(position).unwrap_or_default();
        add_row(change.connection, document, field, value.as_ref(), added_at).await?;
        if let Some(CustomValue::Documents(linked)) = value {
            for (position, other) in (0..).zip(linked) {
                add_link(change.connection, field.id, document, *other, position).await?;
            }
            for other in linked {
                link_back(change, field, *other, document).await?;
            }
        }
        record(change, document, CREATE, field, value.as_ref()).await?;
    }
    Ok(())
}

async fn add_row(
    connection: &mut Connection,
    document: i64,
    field: &CustomField,
    value: Option<&CustomValue>,
    added_at: i64,
) -> Result<(), Error> {
    let mut values: Vec<(&str, Expr)> = vec![
        ("document_id", document.into()),
        ("field_id", field.id.into()),
        ("added_at", added_at.into()),
        ("is_empty", value.is_none().into()),
    ];
    match value {
        None | Some(CustomValue::Documents(_)) => {}
        Some(CustomValue::Text(text)) => {
            values.push(("text_value", text.as_str().into()));
            if let Some((fold, sort)) = folded_value(&field.data_type, text) {
                values.push(("text_fold", fold.into()));
                values.push(("text_sort", sort.into()));
            }
            if field.data_type == "monetary" {
                values.push(("number_value", amount_in(text).into()));
            }
        }
        Some(CustomValue::Date(date)) => values.push(("date_value", (*date).into())),
        Some(CustomValue::Boolean(value)) => values.push(("boolean_value", (*value).into())),
        #[expect(clippy::cast_precision_loss, reason = "the type has 32 bits")]
        Some(CustomValue::Integer(number)) => {
            values.push(("number_value", (*number as f64).into()));
        }
        Some(CustomValue::Number(number)) => values.push(("number_value", (*number).into())),
    }
    let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
    let insert = Query::insert()
        .into_table(Alias::new(VALUES))
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values)
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

async fn add_link(
    connection: &mut Connection,
    field: i64,
    document: i64,
    linked: i64,
    position: i32,
) -> Result<(), Error> {
    let insert = Query::insert()
        .into_table(Alias::new(LINKS))
        .columns(["document_id", "field_id", "linked_document_id", "position"].map(Alias::new))
        .values_panic([
            document.into(),
            field.into(),
            linked.into(),
            position.into(),
        ])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The other end of a new link. The document gets the field if it does not
/// have it, and its list keeps the links that it has.
async fn link_back(
    change: &mut Change<'_>,
    field: &CustomField,
    document: i64,
    linked: i64,
) -> Result<(), Error> {
    let of_document = || {
        let field = Expr::col(Alias::new("field_id")).eq(field.id);
        Expr::col(Alias::new("document_id")).eq(document).and(field)
    };
    let connection = &mut *change.connection;
    let update = Query::update()
        .table(Alias::new(VALUES))
        .value(Alias::new("is_empty"), false)
        .and_where(of_document())
        .take();
    let known = Query::select()
        .column(Alias::new("is_empty"))
        .from(Alias::new(VALUES))
        .and_where(of_document())
        .take();
    let is_known: Option<(bool,)> = connection.fetch_optional(&known).await?;
    let action = if is_known.is_some() {
        connection.execute(&update).await?;
        UPDATE
    } else {
        let value = CustomValue::Documents(Vec::new());
        add_row(connection, document, field, Some(&value), now()).await?;
        CREATE
    };
    let last = Query::select()
        .expr(Func::max(Expr::col(Alias::new("position"))))
        .from(Alias::new(LINKS))
        .and_where(of_document())
        .take();
    let (last,): (Option<i32>,) = connection.fetch_one(&last).await?;
    let position = last.map_or(0, |last| last + 1);
    add_link(connection, field.id, document, linked, position).await?;
    let list = Query::select()
        .column(Alias::new("linked_document_id"))
        .from(Alias::new(LINKS))
        .and_where(of_document())
        .order_by(Alias::new("position"), Order::Asc)
        .take();
    let list: Vec<(i64,)> = connection.fetch_all(&list).await?;
    let touch = Query::update()
        .table(Alias::new("depaper_documents"))
        .value(Alias::new("modified_at"), now())
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .take();
    connection.execute(&touch).await?;
    let this = Query::select().expr(Expr::val(document)).take();
    search::update_later(connection, this).await?;
    let list = CustomValue::Documents(list.into_iter().map(|(id,)| id).collect());
    record(change, document, action, field, Some(&list)).await
}

async fn record(
    change: &mut Change<'_>,
    document: i64,
    action: &'static str,
    field: &CustomField,
    value: Option<&CustomValue>,
) -> Result<(), Error> {
    let changes = json!({ "custom_fields": {
        "type": "custom_field",
        "field": field.name,
        "value": field.in_words(value),
    } });
    history::record(change, action, document, document, &changes).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data_type: &str, value: Value) -> Result<Option<Value>, String> {
        let field = CustomField {
            id: 3,
            name: "Field".into(),
            data_type: data_type.into(),
            choices: vec![("a1".into(), "open".into())],
        };
        let read = field.read(&value)?;
        // What the server keeps for later gives the same value again.
        if let Some(value) = &read {
            assert_eq!(field.read(&value.json()).unwrap().as_ref(), Some(value));
        }
        Ok(read.map(|value| value.json()))
    }

    #[test]
    fn each_type_takes_its_values() {
        let long = "ä".repeat(128);
        for (data_type, value, expected) in [
            ("string", json!(long), json!(long)),
            ("string", json!(""), json!("")),
            ("longtext", json!("a\nb"), json!("a\nb")),
            (
                "url",
                json!("https://example.test/a"),
                json!("https://example.test/a"),
            ),
            ("url", json!("tel:+1234"), json!("tel:+1234")),
            ("url", json!("mailto:a@b.test"), json!("mailto:a@b.test")),
            ("url", json!(""), json!("")),
            ("date", json!("2024-02-29"), json!("2024-02-29")),
            ("date", json!("2024-2-9"), json!("2024-02-09")),
            ("boolean", json!(true), json!(true)),
            ("boolean", json!("false"), json!(false)),
            (
                "integer",
                json!(-2_147_483_648_i64),
                json!(-2_147_483_648_i64),
            ),
            ("integer", json!("42"), json!(42)),
            ("integer", json!(3.0), json!(3)),
            ("float", json!(1.5), json!(1.5)),
            ("float", json!("160.5"), json!(160.5)),
            ("monetary", json!("1234567890.12"), json!("1234567890.12")),
            ("monetary", json!(11.10), json!("11.1")),
            ("monetary", json!(7), json!("7")),
            ("monetary", json!("EUR11.10"), json!("EUR11.10")),
            ("monetary", json!("USD-12.5"), json!("USD-12.5")),
            (
                "monetary",
                json!("EUR123456789012.10"),
                json!("EUR123456789012.10"),
            ),
            ("monetary", json!(""), json!("")),
            ("select", json!("a1"), json!("a1")),
            ("documentlink", json!([3, 1]), json!([3, 1])),
            ("documentlink", json!(["3", 1]), json!([3, 1])),
            ("documentlink", json!([]), json!([])),
        ] {
            assert_eq!(
                read(data_type, value.clone()),
                Ok(Some(expected)),
                "{data_type} {value}"
            );
            assert_eq!(read(data_type, Value::Null), Ok(None));
        }
    }

    #[test]
    fn each_type_refuses_other_values() {
        for (data_type, value) in [
            ("string", json!("a".repeat(129))),
            ("string", json!(5)),
            ("longtext", json!([])),
            ("url", json!("example.test")),
            ("url", json!("//example.test")),
            ("url", json!("https://")),
            ("url", json!("tel:")),
            ("url", json!("1a:b")),
            ("date", json!("")),
            ("date", json!("2024-02-30")),
            ("date", json!("29.02.2024")),
            ("date", json!("2024-02-29T10:00:00Z")),
            ("date", json!("24-02-29")),
            ("date", json!("2024-+2-09")),
            ("boolean", json!("yes")),
            ("boolean", json!(1)),
            ("integer", json!("")),
            ("integer", json!(2_147_483_648_i64)),
            ("integer", json!(1.5)),
            ("integer", json!(1e300)),
            ("float", json!("abc")),
            ("float", json!("NaN")),
            ("monetary", json!("EUR11")),
            ("monetary", json!("eur11.10")),
            ("monetary", json!("EUR 11.10")),
            ("monetary", json!("€11.10")),
            ("monetary", json!("EUR1,000.00")),
            ("monetary", json!("EUR11.105")),
            ("monetary", json!("12345678901")),
            ("monetary", json!("11.105")),
            ("monetary", json!("EUR")),
            ("monetary", json!(true)),
            ("select", json!("open")),
            ("select", json!("")),
            ("documentlink", json!("1")),
            ("documentlink", json!([1, 1])),
            ("documentlink", json!(["1", 1])),
            ("documentlink", json!(["x"])),
            ("unheard-of", json!("1")),
        ] {
            let problem = read(data_type, value.clone()).unwrap_err();
            assert!(
                problem.starts_with("The field 3 needs "),
                "{data_type} {value}: {problem}"
            );
        }
    }
}
