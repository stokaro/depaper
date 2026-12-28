//! A zone can contain a date far in the future or a date beside its label.

use depaper_dates::{DateOrder, Languages, in_zone};
use time::macros::date;

#[test]
fn the_printed_year_takes_priority_over_unrelated_numbers() {
    let english = Languages::of_text_recognition("eng");
    for (text, expected) in [
        ("Date 14 March 2024", Some(date!(2024 - 03 - 14))),
        (
            "14 March 2024. Pay by 2030/1/9",
            Some(date!(2030 - 01 - 09)),
        ),
        (
            "14 March 2024. Pay by 2030.1.9",
            Some(date!(2030 - 01 - 09)),
        ),
        ("Due 2100-04-03", Some(date!(2100 - 04 - 03))),
        ("02/07/24", Some(date!(2024 - 07 - 02))),
        ("Date 02/07/24", None),
        ("March 2024", None),
        ("29 February 2023", None),
        ("tomorrow", None),
        ("12 March 1899", None),
        ("12 March 1900", Some(date!(1900 - 03 - 12))),
        ("23. April 2025", Some(date!(2025 - 04 - 23))),
    ] {
        assert_eq!(in_zone(text, DateOrder::DMY, &english), expected, "{text}");
    }
}

#[test]
fn a_named_month_must_have_a_day_even_if_its_name_includes_a_number() {
    let languages = Languages::of_text_recognition("vie");
    let read = |s| in_zone(s, DateOrder::DMY, &languages);
    assert_eq!(read("tháng 3 năm 2024"), None);
    assert_eq!(read("5 tháng 3 năm 2024"), Some(date!(2024 - 03 - 05)));
    assert_eq!(read("2024年3月"), None);
    assert_eq!(read("2024年3月5日"), Some(date!(2024 - 03 - 05)));
}

#[test]
fn a_preceding_month_must_not_consume_the_year_of_the_actual_date() {
    let english = Languages::of_text_recognition("eng");
    for text in ["March 2024-03-15", "01/02/2023 and 2024-03-15"] {
        assert_eq!(
            in_zone(text, DateOrder::DMY, &english),
            Some(date!(2024 - 03 - 15))
        );
    }
}

#[test]
fn the_date_order_and_month_names_come_from_the_zone() {
    let german = Languages::of_text_recognition("deu");
    let american = "MDY".parse().unwrap();
    let read = |text| in_zone(text, american, &german);
    assert_eq!(
        read("Rechnung vom 3. März 2024"),
        Some(date!(2024 - 03 - 03))
    );
    assert_eq!(read("04.05.2024"), Some(date!(2024 - 04 - 05)));
    assert_eq!(read("04 May 2024"), None);
    assert_eq!(read("2024-04-05"), Some(date!(2024 - 04 - 05)));
    assert_eq!(
        in_zone("04.05.2024", DateOrder::DMY, &german),
        Some(date!(2024 - 05 - 04))
    );
}
