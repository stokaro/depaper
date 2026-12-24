use depaper_tasks::Task;
use serde_json::{Map, Value, json};

use super::area::Sum;
use super::place::Place;
use super::values::ImportValues;

/// What becomes of the file.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportTarget {
    /// A new document with these values.
    Document(ImportValues),
    /// The newest version of a document that is there already. Everything else
    /// of the document stays.
    Version {
        /// The document, or one of its versions.
        document: i64,
        /// Spaces around it do not count, and an empty one is none.
        label: Option<String>,
    },
}

impl Default for ImportTarget {
    fn default() -> Self {
        Self::Document(ImportValues::default())
    }
}

impl From<ImportValues> for ImportTarget {
    fn from(values: ImportValues) -> Self {
        Self::Document(values)
    }
}

/// The name in `private_input` for the document that gets a version. No client
/// sees it, because the reader of a task can lose the right for the document.
const VERSION_OF: &str = "version_of";

impl ImportTarget {
    /// What the record of the task shows to clients. The names are a part of the
    /// API.
    pub(super) fn to_input(
        &self,
        actor: Option<i64>,
        file_name: &str,
        media_type: &str,
    ) -> Map<String, Value> {
        let label = match self {
            Self::Document(values) => return values.to_input(file_name, media_type),
            Self::Version { label, .. } => label.as_deref(),
        };
        let mut overrides = Map::from_iter([
            ("remote_ocr".to_owned(), false.into()),
            ("skip_asn_if_exists".to_owned(), false.into()),
        ]);
        let given = [
            ("actor_id", actor.map(Value::from)),
            ("owner_id", actor.map(Value::from)),
            ("version_label", label.map(Value::from)),
        ];
        for (name, value) in given {
            overrides.extend(value.map(|value| (name.to_owned(), value)));
        }
        Map::from_iter([
            ("filename".to_owned(), file_name.into()),
            ("mime_type".to_owned(), media_type.into()),
            ("overrides".to_owned(), overrides.into()),
        ])
    }

    /// What must be the same when a client sends a file again with its key: the
    /// file, and also the document that gets it as a version. Otherwise a client
    /// with a wrong address would believe that the version is there.
    pub(super) fn key_checksum(&self, checksum: String) -> String {
        match self {
            Self::Document(_) => checksum,
            Self::Version { document, .. } => {
                let mut sum = Sum::new();
                sum.add(format!("version of {document}: {checksum}").as_bytes());
                sum.checksum()
            }
        }
    }

    /// The part of the record that no client sees.
    pub(super) fn to_private_input(&self, place: &Place) -> Value {
        let mut input = place.to_json();
        if let Self::Version { document, .. } = self {
            input[VERSION_OF] = json!(document);
        }
        input
    }

    pub(super) fn of_task(task: &Task) -> Self {
        let private = task.private_input.as_deref();
        let private = private.and_then(|input| serde_json::from_str::<Value>(input).ok());
        let document = private.and_then(|input| input[VERSION_OF].as_i64());
        match document {
            None => Self::Document(ImportValues::of_task(task)),
            Some(document) => {
                let overrides = task.input_value("overrides").unwrap_or_default();
                let label = overrides["version_label"].as_str();
                Self::Version {
                    document,
                    label: label.map(Into::into),
                }
            }
        }
    }
}

/// The user who sent a new version.
pub(super) fn sender(task: &Task) -> Option<i64> {
    task.input_value("overrides").unwrap_or_default()["actor_id"].as_i64()
}
