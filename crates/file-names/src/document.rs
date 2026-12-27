//! The data of a document that a template can use.

use jiff::civil;
use jiff::tz::Offset;
use minijinja::Value;
use serde::{Deserialize, Serialize};

use crate::name::clean;
use crate::template::placeholder::of_user;
use crate::template::{Date, List, Map, Record, missing, month_name, text_of_user};

/// Everything that a template can know about a document. A version has the data
/// of its main document.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub id: i64,
    pub title: String,
    /// It can be large, so it can be left out if the template does not need it,
    /// see [`needs_content`](crate::needs_content).
    pub content: Option<String>,
    pub page_count: Option<i64>,
    pub created: civil::Date,
    pub added: jiff::Timestamp,
    pub modified: jiff::Timestamp,
    pub archive_serial_number: Option<i64>,
    pub mime_type: String,
    pub checksum: String,
    pub archive_checksum: Option<String>,
    pub filename: Option<String>,
    pub archive_filename: Option<String>,
    pub original_filename: Option<String>,
    pub owner: Option<Label>,
    pub correspondent: Option<Label>,
    pub document_type: Option<Label>,
    pub storage_path: Option<(Label, String)>,
    pub tags: Vec<Label>,
    pub custom_fields: Vec<CustomField>,
    /// The day of `added` in the time zone of the installation, for `added_day`
    /// and its like.
    pub added_on: civil::Date,
}

/// A record that has a name.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Label {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomField {
    pub name: String,
    /// The name of the type, such as `monetary`.
    pub kind: String,
    /// Nothing if the field is there without a value.
    pub value: Option<CustomValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CustomValue {
    Text(String),
    Date(civil::Date),
    Boolean(bool),
    Integer(i64),
    Float(#[serde(with = "float")] f64),
    Documents(Vec<i64>),
}

/// JSON has no form for an infinite number, and a database can have one.
mod float {
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(number: &f64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(number)
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(deserializer: D) -> Result<f64, D::Error> {
        let number = String::deserialize(deserializer)?;
        number.parse().map_err(de::Error::custom)
    }
}

fn cleaned(text: &str) -> Value {
    text_of_user(&clean(text))
}

fn or_missing(name: Option<&Label>) -> Value {
    name.map_or_else(missing, |label| cleaned(&label.name))
}

fn optional<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or_else(|| ().into(), Into::into)
}

fn text(text: Option<&String>) -> Value {
    text.map_or_else(|| ().into(), |text| text_of_user(text))
}

/// An owner or a tag, as a map.
fn map(label: &Label, name: &'static str) -> Value {
    let name = (name, text_of_user(&label.name));
    Map::from_iter([name, ("id", label.id.into())]).into()
}

/// A correspondent, a type or a storage path. It prints its name.
fn record(kind: &'static str, label: &Label, path: Option<&String>) -> Value {
    let fields = vec![
        ("id", label.id.into()),
        ("name", text_of_user(&label.name)),
        ("path", text(path)),
    ];
    Value::from_object(Record {
        kind,
        id: label.id,
        name: of_user(&label.name).into_owned(),
        fields,
    })
}

fn moment(time: jiff::Timestamp) -> Value {
    Date::Moment(Offset::UTC.to_datetime(time), Some(0)).into()
}

/// `created`, `created_year` and so on.
pub(crate) fn dates(names: [&'static str; 7], day: civil::Date) -> [(&'static str, Value); 7] {
    let month = month_name(day.month());
    let year = format!("{:04}", day.year());
    let [all, long, short, number, name, name_short, of_month] = names;
    [
        (all, day.to_string().into()),
        (short, year[2..].into()),
        (long, year.into()),
        (number, format!("{:02}", day.month()).into()),
        (name, month.into()),
        (name_short, month[..3].into()),
        (of_month, format!("{:02}", day.day()).into()),
    ]
}

/// The variable `custom_fields`: a map with a type and a value for each name.
pub(crate) fn fields_by_name(fields: &[CustomField]) -> Value {
    let fields = fields.iter().map(|field| {
        let value = match &field.value {
            None => ().into(),
            Some(CustomValue::Text(text)) => cleaned(text),
            Some(CustomValue::Date(day)) => Date::Day(*day).into(),
            Some(CustomValue::Boolean(value)) => (*value).into(),
            Some(CustomValue::Integer(number)) => (*number).into(),
            Some(CustomValue::Float(number)) => (*number).into(),
            Some(CustomValue::Documents(documents)) => {
                let documents = documents.iter().copied().map(Value::from);
                documents.collect::<List>().into()
            }
        };
        let parts = [("type", field.kind.as_str().into()), ("value", value)];
        let parts: Map = parts.into_iter().collect();
        (clean(&field.name).into_owned(), parts.into())
    });
    fields.collect::<Map>().into()
}

impl Document {
    /// An invented document that has a value everywhere, but no custom field. It
    /// shows whether a template can work.
    #[must_use]
    pub fn example() -> Self {
        let label = |name: &str| Label {
            id: 1,
            name: name.into(),
        };
        let time = "2024-05-06T07:08:09Z".parse().unwrap_or_default();
        Self {
            id: 1,
            title: "Invoice".into(),
            content: Some("Invoice 2024-05".into()),
            page_count: Some(1),
            created: civil::date(2024, 5, 6),
            added: time,
            modified: time,
            archive_serial_number: Some(1),
            mime_type: "application/pdf".into(),
            checksum: "0".repeat(64),
            archive_checksum: Some("1".repeat(64)),
            filename: Some("0000001.pdf".into()),
            archive_filename: Some("0000001.pdf".into()),
            original_filename: Some("invoice.pdf".into()),
            owner: Some(label("ada")),
            correspondent: Some(label("Acme")),
            document_type: Some(label("Invoice")),
            storage_path: Some((label("Invoices"), "{{ title }}".into())),
            tags: vec![label("Paid"), label("Tax")],
            custom_fields: Vec::new(),
            added_on: civil::date(2024, 5, 6),
        }
    }

    /// The example with a text in each custom field that the template can name:
    /// all its words, and all texts in quotes.
    pub(crate) fn with_fields_of(template: &str) -> Self {
        let words = template.split(|c: char| c != '_' && !c.is_alphanumeric());
        let names = words.chain(template.split(['\'', '"']));
        let custom_fields = names.map(|name| CustomField {
            name: name.into(),
            kind: "string".into(),
            value: Some(CustomValue::Text("text".into())),
        });
        Self {
            custom_fields: custom_fields.collect(),
            ..Self::example()
        }
    }

    /// The names of the tags in their order: by the characters, so that it is
    /// the same with every database.
    fn tag_names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.tags.iter().map(|tag| tag.name.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// The variable `document`: a map with these keys in this order.
    fn all(&self) -> Value {
        let labeled =
            |kind, label: Option<&Label>| optional(label.map(|label| record(kind, label, None)));
        let path = self.storage_path.as_ref();
        let path = path.map(|(label, path)| record("StoragePath", label, Some(path)));
        let mut tags: Vec<_> = self.tags.iter().collect();
        tags.sort_unstable_by_key(|tag| &tag.name);
        let tags: List = tags.into_iter().map(|tag| map(tag, "name")).collect();
        let owner = self.owner.as_ref().map(|owner| map(owner, "username"));
        Map::from_iter([
            ("id", self.id.into()),
            ("pk", self.id.into()),
            ("title", text_of_user(&self.title)),
            ("content", text(self.content.as_ref())),
            ("page_count", optional(self.page_count)),
            ("created", Date::Day(self.created).into()),
            ("added", moment(self.added)),
            ("modified", moment(self.modified)),
            (
                "archive_serial_number",
                optional(self.archive_serial_number),
            ),
            ("mime_type", text_of_user(&self.mime_type)),
            ("checksum", text_of_user(&self.checksum)),
            ("archive_checksum", text(self.archive_checksum.as_ref())),
            ("filename", text(self.filename.as_ref())),
            ("archive_filename", text(self.archive_filename.as_ref())),
            ("original_filename", text(self.original_filename.as_ref())),
            ("owner", optional(owner)),
            ("tags", tags.into()),
            (
                "correspondent",
                labeled("Correspondent", self.correspondent.as_ref()),
            ),
            (
                "document_type",
                labeled("DocumentType", self.document_type.as_ref()),
            ),
            ("storage_path", optional(path)),
        ])
        .into()
    }

    /// The variables of the template.
    pub(crate) fn values(&self) -> Value {
        let tags = self.tag_names();
        let original = self.original_filename.as_deref();
        let original = original.map(|name| match name.rsplit_once('.') {
            Some((name, _)) if !name.is_empty() => name,
            _ => name,
        });
        let names = |names: Vec<&str>| names.into_iter().map(text_of_user).collect::<List>();
        let mut all = vec![
            ("title", cleaned(&self.title)),
            ("correspondent", or_missing(self.correspondent.as_ref())),
            ("document_type", or_missing(self.document_type.as_ref())),
            ("tag_list", cleaned(&tags.join(","))),
            ("tag_name_list", names(tags).into()),
            (
                "asn",
                self.archive_serial_number
                    .map_or_else(missing, |number| number.to_string().into()),
            ),
            (
                "owner_username",
                self.owner
                    .as_ref()
                    .map_or_else(missing, |owner| text_of_user(&owner.name)),
            ),
            ("original_name", original.map_or_else(missing, text_of_user)),
            ("doc_pk", format!("{:07}", self.id).into()),
            ("custom_fields", fields_by_name(&self.custom_fields)),
            ("document", self.all()),
        ];
        all.extend(dates(
            [
                "created",
                "created_year",
                "created_year_short",
                "created_month",
                "created_month_name",
                "created_month_name_short",
                "created_day",
            ],
            self.created,
        ));
        all.extend(dates(
            [
                "added",
                "added_year",
                "added_year_short",
                "added_month",
                "added_month_name",
                "added_month_name_short",
                "added_day",
            ],
            self.added_on,
        ));
        Value::from_pairs(all)
    }
}
