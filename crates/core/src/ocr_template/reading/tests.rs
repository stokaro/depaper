//! Text left by the reader. A blank rectangle and a page we could not
//! draw must have different effects on other zones of the same field.
use std::time::Duration;

use super::*;
use depaper_matching::{Limit, Stop};

fn zone(name: &str) -> OcrZone {
    OcrZone {
        name: name.into(),
        target: "title".into(),
        ocr_language: "eng".into(),
        transform: "none".into(),
        ..OcrZone::default()
    }
}

fn read(zone: &OcrZone, raw: &str) -> ZoneText {
    let runner = Runner::new("unused".into(), Limit::new(Duration::ZERO), Stop::new());
    zone.read_text(raw, DateOrder::DMY, &runner)
}

#[test]
fn keep_the_day_and_month_after_a_date_transform() {
    let order = DateOrder::DMY;
    let mut stamp = OcrZone {
        transform: "date".into(),
        target: "created".into(),
        date_format: "%Y-%d-%m".into(),
        ..zone("Printed")
    };
    let reading = read(&stamp, "2024-03-05");
    assert_eq!(reading.value.as_deref(), Some("2024-05-03"));
    let fields = BTreeMap::from([(8, Definition::new(8, DataType::Date))]);
    let input = |z: &OcrZone| {
        assemble(
            std::slice::from_ref(z),
            std::slice::from_ref(&reading),
            &Default::default(),
            &fields,
            order,
        )
    };
    assert_eq!(input(&stamp).created.unwrap().to_string(), "2024-05-03");
    stamp.target = "custom_field".into();
    stamp.custom_field_id = Some(8);
    assert_eq!(input(&stamp).fields[&8].json(), "2024-05-03");
}

#[test]
fn separators_never_consume_the_value_of_the_previous_zone() {
    let [a, b, c] = ["A", "B", "C"].map(zone);
    let name = read(&a, "Acme Inc.");
    let empty = read(&b, "");
    let parts = [(&a, &name), (&b, &empty), (&c, &empty)];
    for format in ["{A} / {B}", "{A}{B}", "{A} - {B} / {C}"] {
        assert_eq!(
            combine(&parts, Some(format)).as_deref(),
            Some("Acme Inc."),
            "{format}"
        );
    }
}
#[test]
fn a_spaced_dash_is_not_a_minus_sign() {
    use serde_json::json;
    let input = |text, kind| {
        zone("Total")
            .custom_value(text, &Definition::new(1, kind), DateOrder::DMY)
            .unwrap()
            .json()
    };
    assert_eq!(input("Item - 17", DataType::Integer), json!(17));
    assert_eq!(
        input("Total - CHF 88", DataType::Monetary),
        json!("CHF88.00")
    );
    assert_eq!(
        input("Total -CHF 88", DataType::Monetary),
        json!("CHF-88.00")
    );
}

#[test]
fn the_transform_comes_before_validation() {
    let mut number = zone("Number");
    number.transform = "numeric".into();
    let line = "  Invoice number 48213 \n";
    assert_eq!(read(&number, line).value.as_deref(), Some("48213"));
    assert_eq!(
        read(&number, "7,310.50-").value.as_deref(),
        Some("7,310.50-")
    );
    assert_eq!(read(&number, "Invoice no.").value, None);
    number.validation_regex = r"\d+".into();
    let failed = read(&number, line);
    assert_eq!(failed.value.as_deref(), Some("48213"));
    assert_eq!(failed.regex_match, Some(false));
    assert_eq!(read(&number, "   ").regex_match, None);
    assert_eq!(combine(&[(&number, &failed)], None), None);
}

#[test]
fn transforms_keep_punctuation_inside_and_use_the_first_language() {
    let mut part = zone("Description");
    for (transform, input, expected) in [
        ("none", "  AB!  ", Some("AB!")),
        ("strip", "\t  AB!\n", Some("AB!")),
        ("strip_punctuation", " «Ref. 4-B» ", Some("Ref. 4-B")),
        ("uppercase", " Straße ", Some("STRASSE")),
        ("lowercase", " ÄRGER ", Some("ärger")),
        ("qr_code", " code/1 ", Some("code/1")),
        ("date", "Date 14 March 2024", Some("2024-03-14")),
        ("date", "Invoice March 2024", None),
    ] {
        part.transform = transform.into();
        assert_eq!(read(&part, input).value.as_deref(), expected, "{input}");
    }
    part.ocr_language = "deu+eng".into();
    assert_eq!(read(&part, "14 March 2024").value, None);
    part.date_format = "%m/%d/%Y".into();
    assert_eq!(
        read(&part, "04/05/2024").value.as_deref(),
        Some("2024-04-05")
    );
    assert_eq!(read(&part, "12/31/1899").value, None);
    let far = format!("{} Date 14 März 2024", "ä".repeat(256));
    assert_eq!(read(&part, &far).value, None);
}

#[test]
fn an_optional_part_loses_only_its_separator() {
    let [a, b, c] = ["A", "B", "C"].map(zone);
    let first = read(&a, "a");
    let last = read(&c, "c");
    let empty = read(&b, " ");
    let parts = [(&a, &first), (&b, &empty), (&c, &last)];
    assert_eq!(combine(&parts, None).as_deref(), Some("a c"));
    for (format, expected) in [
        ("{A} / {B} / {C}", "a / c"),
        ("{B} | {A} - {C}", "a - c"),
        ("{C} : {A} , {B}", "c : a"),
        ("Invoice {A} / {B} / {C}.", "Invoice a / c."),
        ("{A} / {Unknown}", "a"),
    ] {
        assert_eq!(combine(&parts, Some(format)).as_deref(), Some(expected));
    }
    assert_eq!(combine(&[(&b, &empty)], Some("No. {B}")), None);
    assert_eq!(combine(&parts, Some("A literal")), None);
    assert_eq!(combine(&parts, Some("{A}\0suffix")), None);
    let missing = ZoneText::default();
    let parts = [(&a, &first), (&b, &missing), (&c, &last)];
    assert_eq!(combine(&parts, Some("{A} / {B} / {C}")), None);
    let failed = read(
        &OcrZone {
            transform: "date".into(),
            ..b.clone()
        },
        "wrong",
    );
    assert_eq!(combine(&[(&a, &first), (&b, &failed)], None), None);
}
