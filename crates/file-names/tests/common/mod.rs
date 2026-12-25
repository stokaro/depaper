//! The document that the templates of these tests describe.

use depaper_file_names::{CustomField, CustomValue, Document, Label, Runner};
use jiff::civil::date;

pub fn runner() -> Runner {
    Runner::new(env!("CARGO_BIN_EXE_depaper-file-names").into())
}

fn label(id: i64, name: &str) -> Label {
    Label {
        id,
        name: name.into(),
    }
}

pub fn document() -> Document {
    let field = |name: &str, kind, value| CustomField {
        name: name.into(),
        kind: str::to_owned(kind),
        value,
    };
    let text = |text: &str| Some(CustomValue::Text(text.into()));
    Document {
        id: 12,
        title: "Größe First: a/b \"doc\"".into(),
        content: Some("Dear Ms. Smith,\nthis is ☃ text.\n\nBye".into()),
        page_count: Some(3),
        created: date(2024, 3, 15),
        added: "2024-05-31T23:30:05.123456Z".parse().unwrap(),
        modified: "2024-06-01T10:00:00Z".parse().unwrap(),
        archive_serial_number: Some(7),
        mime_type: "application/pdf".into(),
        checksum: "abc".into(),
        archive_checksum: None,
        filename: Some("a/b.pdf".into()),
        archive_filename: None,
        original_filename: Some("scan.2024.pdf".into()),
        owner: Some(label(3, "anna")),
        correspondent: Some(label(4, "Acme")),
        document_type: None,
        storage_path: None,
        tags: vec![label(1, "zeta"), label(2, "Alpha")],
        custom_fields: vec![
            field("Total", "monetary", text("EUR12.50")),
            field("Paid", "boolean", Some(CustomValue::Boolean(true))),
            field("Count", "integer", Some(CustomValue::Integer(3))),
            field("Due", "date", Some(CustomValue::Date(date(2024, 12, 30)))),
            field("Empty", "string", None),
            field("Ratio", "float", Some(CustomValue::Float(2.5))),
            field(
                "Links",
                "documentlink",
                Some(CustomValue::Documents(vec![1, 2])),
            ),
        ],
        added_on: date(2024, 5, 31),
    }
}
