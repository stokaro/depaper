use depaper_tasks::{Task, Trigger};
use serde_json::{Map, Value, json};

use super::Described;
use crate::document::custom_field::date;
use crate::sharing::Holders;
use crate::{Date, Grants};

/// What the source of a file knows about the new document. Everything is
/// optional, and a value wins over everything that the import finds itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportValues {
    /// A longer one than 127 characters is cut.
    pub title: Option<String>,
    pub created: Option<Date>,
    pub correspondent_id: Option<i64>,
    pub document_type_id: Option<i64>,
    pub storage_path_id: Option<i64>,
    pub tags: Vec<i64>,
    pub archive_serial_number: Option<i64>,
    /// Values in the form of the API, by the ID of the field. Null adds a field
    /// without a value.
    pub custom_fields: Vec<(i64, Value)>,
    /// Without an owner, everybody can see the document.
    pub owner_id: Option<i64>,
    /// Who else may see and change the document.
    pub grants: Grants,
}

/// The names in the record of a task. They are a part of the API.
impl ImportValues {
    /// Clients see it as `input_data`.
    pub(super) fn to_input(&self, file: &Described) -> Map<String, Value> {
        let fields = self.custom_fields.iter();
        let fields = fields.map(|(id, value)| (id.to_string(), value.clone()));
        let fields: Map<_, _> = fields.collect();
        let list = |ids: &Vec<i64>| (!ids.is_empty()).then(|| json!(ids));
        let Grants { view, change } = &self.grants;
        // Nobody has given a name to a file that was in the folder already.
        let name = (file.trigger != Trigger::FolderConsume).then(|| file.name.as_str().into());
        let given = [
            ("filename", name),
            ("title", self.title.as_deref().map(Value::from)),
            ("created", self.created.map(|date| date.to_string().into())),
            ("correspondent_id", self.correspondent_id.map(Value::from)),
            ("document_type_id", self.document_type_id.map(Value::from)),
            ("storage_path_id", self.storage_path_id.map(Value::from)),
            ("tag_ids", list(&self.tags)),
            ("asn", self.archive_serial_number.map(Value::from)),
            (
                "custom_fields",
                (!fields.is_empty()).then_some(Value::Object(fields)),
            ),
            ("owner_id", self.owner_id.map(Value::from)),
            ("view_users", list(&view.users)),
            ("view_groups", list(&view.groups)),
            ("change_users", list(&change.users)),
            ("change_groups", list(&change.groups)),
        ];
        let mut overrides = Map::from_iter([
            // Clients of the reference find these two always.
            ("remote_ocr".to_owned(), false.into()),
            ("skip_asn_if_exists".to_owned(), false.into()),
        ]);
        for (name, value) in given {
            overrides.extend(value.map(|value| (name.to_owned(), value)));
        }
        Map::from_iter([
            ("filename".to_owned(), file.name.as_str().into()),
            ("mime_type".to_owned(), file.media_type.as_str().into()),
            ("overrides".to_owned(), overrides.into()),
        ])
    }

    pub(super) fn of_task(task: &Task) -> Self {
        let overrides = task.input_value("overrides").unwrap_or_default();
        let number = |name: &str| overrides[name].as_i64();
        let list = |name: &str| {
            let ids = overrides[name].as_array().into_iter().flatten();
            ids.filter_map(Value::as_i64).collect()
        };
        let fields = overrides["custom_fields"].as_object().into_iter().flatten();
        let mut custom_fields: Vec<_> = fields
            .filter_map(|(id, value)| Some((id.parse().ok()?, value.clone())))
            .collect();
        // The object has its keys in the order of texts, 10 before 9.
        custom_fields.sort_by_key(|(id, _)| *id);
        Self {
            title: overrides["title"].as_str().map(Into::into),
            created: overrides["created"].as_str().and_then(date),
            correspondent_id: number("correspondent_id"),
            document_type_id: number("document_type_id"),
            storage_path_id: number("storage_path_id"),
            tags: list("tag_ids"),
            archive_serial_number: number("asn"),
            custom_fields,
            owner_id: number("owner_id"),
            grants: Grants {
                view: Holders {
                    users: list("view_users"),
                    groups: list("view_groups"),
                },
                change: Holders {
                    users: list("change_users"),
                    groups: list("change_groups"),
                },
            },
        }
    }
}

/// The longest name of a file in the usual file systems, in bytes.
const LONGEST_NAME: usize = 255;

/// The name of an uploaded file, as the document keeps it: the last part of a
/// path, in the composed Unicode form, and without the characters that a file
/// system refuses. Signs that nobody sees go too: one that turns the direction
/// of the text can show `exe.txt` as `txt.exe`. Nothing is written under this
/// name.
pub(crate) fn clean_name(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let is_good = |sign: &char| {
        let is_seen = !matches!(
            sign,
            '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}'
                | '\u{feff}'
        );
        is_seen && !sign.is_control() && !r#"<>:"|?*"#.contains(*sign)
    };
    let mut name: String = last.nfc().filter(is_good).collect();
    if name.len() > LONGEST_NAME {
        let end = extension(&name).map_or(0, |extension| extension.len() + 1);
        let end = name.split_off(name.len() - end);
        name.truncate(name.floor_char_boundary(LONGEST_NAME.saturating_sub(end.len())));
        name.push_str(&end);
        name.truncate(name.floor_char_boundary(LONGEST_NAME));
    }
    match name.trim() {
        "" | "." | ".." => "document".into(),
        name => name.into(),
    }
}

fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()).then_some(extension)
}

/// The name of a file without its extension.
pub(crate) fn stem(name: &str) -> &str {
    match extension(name) {
        Some(extension) => &name[..name.len() - extension.len() - 1],
        None => name,
    }
}

/// The most characters of the title of a new document.
const LONGEST_TITLE: usize = 127;

/// The title from the source of the file, or the file name without its
/// extension.
pub(super) fn title(given: Option<&str>, file_name: &str) -> String {
    let stem = stem(file_name);
    let title = given.filter(|title| !title.is_empty()).unwrap_or(stem);
    title.chars().take(LONGEST_TITLE).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_an_upload_is_only_a_name() {
        for (name, expected) in [
            ("scan.pdf", "scan.pdf"),
            ("../../a/b.txt", "b.txt"),
            (r"C:\Users\ada\b.txt", "b.txt"),
            ("a\0b\n.txt", "ab.txt"),
            ("what? \"is\" <this>.pdf", "what is this.pdf"),
            ("Mu\u{308}ller.pdf", "Müller.pdf"),
            ("invoice\u{202e}fdp.txt", "invoicefdp.txt"),
            ("\u{feff}a\u{200b}\u{2066}b\u{2069}.txt", "ab.txt"),
            ("\u{200b}.\u{200f}.", "document"),
            (" .. ", "document"),
            ("/", "document"),
            ("", "document"),
        ] {
            assert_eq!(clean_name(name), expected, "{name:?}");
        }
        let long = clean_name(&format!("{}.pdf", "ä".repeat(200)));
        assert_eq!(long, format!("{}.pdf", "ä".repeat(125)));
        assert_eq!(clean_name(&format!("a.{}", "b".repeat(400))).len(), 255);
    }

    #[test]
    fn the_title_is_the_given_one_or_the_name_of_the_file() {
        assert_eq!(title(Some("{{ created }}"), "a.pdf"), "{{ created }}");
        assert_eq!(title(None, "2020 letter.v2.pdf"), "2020 letter.v2");
        assert_eq!(title(Some(""), "README"), "README");
        assert_eq!(title(None, ".pdf"), ".pdf");
        assert_eq!(title(Some(&"ü".repeat(200)), "a.pdf"), "ü".repeat(127));
    }
}
