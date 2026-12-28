use super::*;
use crate::DataType;
use serde_json::json;

fn value(text: &str, language: &str, kind: DataType) -> Option<serde_json::Value> {
    let zone = OcrZone {
        ocr_language: language.into(),
        ..OcrZone::default()
    };
    let field = Definition::new(4, kind);
    zone.custom_value(text, &field, DateOrder::DMY)
        .map(|v| v.json())
}

#[test]
fn the_type_and_first_language_decide_what_a_number_means() {
    use DataType::{Float, Integer, Monetary};
    for (text, language, kind, expected) in [
        ("Number 7,310", "eng", Integer, json!(7310)),
        ("PO-7310", "eng", Integer, json!(7310)),
        ("No. 7,310", "eng", Integer, json!(null)),
        ("7.310", "deu+eng", Integer, json!(7310)),
        ("7.310", "eng", Integer, json!(null)),
        ("7,25", "deu", Float, json!(7.25)),
        ("CHF 88", "eng", Monetary, json!("CHF88.00")),
        ("(88.10)", "eng", Monetary, json!("-88.10")),
        ("CHF 88 EUR", "eng", Monetary, json!(null)),
        ("CHF -88.10", "eng", Monetary, json!("CHF-88.10")),
        ("88.123", "eng", Monetary, json!(null)),
        ("4-7", "eng", Integer, json!(null)),
        ("Total amount 512.40", "eng", Monetary, json!("512.40")),
        ("129.40.", "eng", Monetary, json!(null)),
        ("-€ 1.032,5", "deu", Monetary, json!("EUR-1032.50")),
        ("1\u{202f}240,05 €", "fra", Monetary, json!("EUR1240.05")),
        ("CHF 10000000000.00", "eng", Monetary, json!(null)),
        ("10000000000", "eng", Integer, json!(null)),
        ("-2147483648", "eng", Integer, json!(-2147483648_i64)),
        ("Order 2,035", "zzz", Integer, json!(2035)),
        ("7.0", "eng", Integer, json!(null)),
    ] {
        let actual = value(text, language, kind).unwrap_or_default();
        assert_eq!(actual, expected, "{text} in {language}");
    }
    assert!(value(&format!("{} 1", "x".repeat(256)), "eng", Integer).is_none());
}

#[test]
fn the_same_checks_as_a_document_edit_apply_to_text_dates_and_flags() {
    use DataType::{Boolean, Date, DocumentLink, LongText, Select, String, Url};
    for positive in ["True", "YES", "1", "Ja", "oui", "si", "x"] {
        assert_eq!(value(positive, "eng", Boolean), Some(json!(true)));
    }
    for negative in ["FALSE", "No", "0", "Nein", "non"] {
        assert_eq!(value(negative, "eng", Boolean), Some(json!(false)));
    }
    for (text, kind) in [
        ("maybe", Boolean),
        ("next week", Date),
        ("42", DocumentLink),
        ("x", Select),
        ("invalid", Url),
    ] {
        assert_eq!(value(text, "eng", kind), None);
    }
    let long = "ä".repeat(129);
    assert_eq!(value(&long, "eng", String), None);
    assert_eq!(value(&long, "eng", LongText), Some(json!(long)));
    assert_eq!(
        value("Date 14 March 2024", "eng", Date),
        Some(json!("2024-03-14"))
    );
    assert_eq!(
        value("https://example.test", "eng", Url),
        Some(json!("https://example.test"))
    );
}

#[test]
fn values_are_independent_and_preserve_the_zone_order() {
    let make = |name: &str, target: &str, position| OcrZone {
        name: name.into(),
        target: target.into(),
        position,
        ocr_language: "eng".into(),
        ..OcrZone::default()
    };
    let mut zones = vec![
        make("first", "title", 2),
        make("second", "title", 1),
        make("date", "created", 3),
        make("number", "asn", 4),
        make("amount", "custom_field", 5),
        make("stale", "custom_field", 6),
    ];
    zones[4].custom_field_id = Some(8);
    zones[5].custom_field_id = Some(7);
    let readings = [
        "street",
        "Marlowe",
        "14 March 2024",
        "000087",
        "CHF 88",
        "42",
    ]
    .map(|s| ZoneText {
        value: Some(s.into()),
        regex_match: None,
    });
    let fields = BTreeMap::from([
        (8, Definition::new(8, DataType::Monetary)),
        (7, Definition::new(7, DataType::Select)),
    ]);
    let values = assemble(
        &zones,
        &readings,
        &Default::default(),
        &fields,
        DateOrder::DMY,
    );
    assert_eq!(values.title.as_deref(), Some("Marlowe street"));
    assert_eq!(values.created.unwrap().to_string(), "2024-03-14");
    assert_eq!(values.serial, Some(87));
    assert_eq!(values.fields.len(), 1);
    assert_eq!(values.fields[&8].json(), json!("CHF88.00"));
    let mut reordered = readings;
    reordered[3] = ZoneText::default();
    reordered[1].value = Some("ä".repeat(132));
    let values = assemble(
        &zones,
        &reordered,
        &Default::default(),
        &fields,
        DateOrder::DMY,
    );
    assert_eq!(values.title, Some("ä".repeat(128)));
    assert_eq!(values.serial, None);
    assert_eq!(values.fields.len(), 1);
}

#[test]
fn only_a_whole_serial_number_in_range_can_be_assigned() {
    assert_eq!(serial("0007310"), Some(7310));
    assert_eq!(serial("4294967295"), Some(4_294_967_295));
    for text in ["", "+1", "-1", "1,002", "4 2", "4294967296"] {
        assert_eq!(serial(text), None, "{text}");
    }
}
