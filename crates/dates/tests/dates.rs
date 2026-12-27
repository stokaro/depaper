//! Which dates are found, with the results that the task (#109) has for 22 December 2026.

use std::time::{Duration, Instant};

use depaper_dates::{DateOrder, DateSearch, Languages, Rules};
use time::Date;
use time::macros::date;

const TODAY: Date = date!(2026 - 12 - 22);

fn search(order: &str, languages: &str) -> DateSearch {
    let languages = Languages::of_codes(languages).unwrap();
    DateSearch::new(order.parse().unwrap(), languages, Rules::default())
}

fn all(search: &DateSearch, text: &str) -> Vec<String> {
    let dates = search.find(text, TODAY, || false);
    dates.map(|date| date.to_string()).collect()
}

/// The first date, or an empty text.
fn first(search: &DateSearch, text: &str) -> String {
    all(search, text).into_iter().next().unwrap_or_default()
}

#[test]
fn the_order_decides_between_two_readings() {
    let orders = ["DMY", "MDY", "YMD"].map(|order| search(order, "en"));
    for (text, expected) in [
        ("03/04/2021", ["2021-04-03", "2021-03-04", "2021-04-03"]),
        ("2021-04-03", ["2021-04-03"; 3]),
        ("21-04-03", ["2003-04-21", "2003-04-21", "2021-04-03"]),
        ("04/13/2021", ["2021-04-13"; 3]),
        ("3rd April 2021", ["2021-04-03"; 3]),
        ("April 3, 2021", ["2021-04-03"; 3]),
        ("03-Apr-2021", ["2021-04-03"; 3]),
        ("April 2021", ["2021-04-01"; 3]),
        ("01.01.99", ["1999-01-01", "1999-01-01", ""]),
        ("31.02.2021", [""; 3]),
        ("23.12.2026", [""; 3]),
        ("01.01.1900", [""; 3]),
        ("20210403", [""; 3]),
    ] {
        let found = orders.each_ref().map(|search| first(search, text));
        assert_eq!(found, expected, "{text}");
    }
}

#[test]
fn a_year_at_the_start_can_have_the_day_behind_it() {
    let search = search("YDM", "en");
    for (text, expected) in [
        ("2021/04/03", "2021-03-04"),
        ("2021-04-13", "2021-04-13"),
        ("21/04/03", "2021-03-04"),
        ("03/04/2021", "2021-03-04"),
    ] {
        assert_eq!(first(&search, text), expected, "{text}");
    }
}

#[test]
fn a_date_stands_alone() {
    let search = search("DMY", "en");
    for text in [
        "Order 03.04.2021",
        "x03.04.2021",
        "_03.04.2021_",
        "(03.04.2021)",
        "03.04.2021.",
        "03.04.2021, 12:30",
        "Invoice 2021-04-03",
        "2021-04-03T10:00:00Z",
        "2021-04-03 10:00",
        "03. 04. 2021",
        "03 / 04 / 2021",
        "3/4-2021",
        "3.4.21",
        "3\u{2013}4\u{2013}2021",
        "1. 03.04.2021",
        "yesterday 03.04.2021",
        "on the 3rd of April, 2021",
        "Apr. 3rd 2021",
        "3 Apr '21",
        "3APRIL2021",
        "2021\u{5e74}4\u{6708}3\u{65e5}",
        "3 April\n2021",
        "3 April,\r\n  2021",
        "invoice_2021-04-03_17.pdf",
    ] {
        assert_eq!(first(&search, text), "2021-04-03", "{text}");
    }
    for text in [
        "103.04.2021",
        "03.04.20211",
        "03.04.2021x",
        "03.04.202",
        "10.12.10.11",
        "1.2.3.4",
        "3 April 21 o'clock",
        "Aprils 2021",
        "April",
        "99.99.2021",
        "31 April 2021",
        "April 31, 2021",
        "45 April 2021",
        "03.04.\n2021",
        "Page 1/2 - 2021",
        "",
    ] {
        assert_eq!(first(&search, text), "", "{text}");
    }
}

#[test]
fn a_month_and_a_year_are_the_first_of_the_month() {
    let search = search("DMY", "en");
    for text in [
        "April 2021",
        "April, 2021",
        "Apr. 2021",
        "No. 3\nApril 2021",
        "2021\u{5e74}4\u{6708}",
    ] {
        assert_eq!(first(&search, text), "2021-04-01", "{text}");
    }
}

#[test]
fn a_wrong_date_does_not_hide_the_next_one() {
    let search = search("DMY", "en");
    let text =
        "Born 01.01.1900, due 31.02.2021 or 24.12.2030, order 03.04.2021, delivery 05.06.2022";
    assert_eq!(all(&search, text), ["2021-04-03", "2022-06-05"]);

    let rules = Rules {
        ignored: [date!(2021 - 04 - 03)].into(),
    };
    let languages = Languages::of_codes("en").unwrap();
    let search = DateSearch::new(DateOrder::DMY, languages, rules);
    assert_eq!(all(&search, text), ["2022-06-05"]);
}

#[test]
fn the_name_of_a_month_has_a_language() {
    for (language, texts) in [
        (
            "de",
            &[
                "5. März 2021",
                "5. Mrz. 2021",
                "05.MÄRZ 2021",
                "den 5. Marz 2021",
            ][..],
        ),
        ("fr", &["5 mars 2021"]),
        ("es", &["5 de marzo de 2021", "5 marzo 2021"]),
        ("pt", &["5 de março de 2021"]),
        ("ca", &["5 de març del 2021"]),
        ("it", &["5 marzo 2021"]),
        ("nl", &["5 maart 2021"]),
        ("pl", &["5 marca 2021 r."]),
        ("ru", &["5 марта 2021 г."]),
        ("uk", &["5 березня 2021 р."]),
        ("hu", &["2021. március 5."]),
        ("tr", &["5 Mart 2021", "5 MART 2021"]),
        ("el", &["5 Μαρτίου 2021"]),
        ("vi", &["5 tháng 3, 2021", "ngày 5 tháng 3 năm 2021"]),
        ("gd", &["5 dhen Mhàrt 2021"]),
    ] {
        let own = search("DMY", language);
        for text in texts {
            assert_eq!(first(&own, text), "2021-03-05", "{language}: {text}");
        }
    }
    assert_eq!(first(&search("DMY", "en"), "5. März 2021"), "");
    assert_eq!(first(&search("DMY", "fr"), "1er avril 2021"), "2021-04-01");
    assert_eq!(
        first(&search("DMY", "ca"), "3 d\u{2019}abril del 2021"),
        "2021-04-03"
    );
}

#[test]
fn a_year_with_two_digits_is_not_a_hundred_years_ago() {
    let search = search("DMY", "en");
    for (text, expected) in [
        ("21.12.26", "2026-12-21"),
        ("22.12.26", "2026-12-22"),
        // Dates of the future do not count.
        ("23.12.26", ""),
        ("01.01.27", ""),
        ("21.12.68", ""),
        ("Payment until 15.01.27, bill of 21.12.2026", "2026-12-21"),
        ("21.12.69", "1969-12-21"),
        ("29.02.24", "2024-02-29"),
        ("29.02.23", ""),
    ] {
        assert_eq!(first(&search, text), expected, "{text}");
    }
}

#[test]
fn a_date_can_have_another_number_behind_another_sign() {
    let search = search("DMY", "en");
    let period = "01.02.24-29.02.24";
    assert_eq!(all(&search, period), ["2024-02-01", "2024-02-29"]);
    for text in [
        "12.03.24-14:30",
        "12.03.24/14:30",
        "12.03.24/001",
        "7-12.03.24",
    ] {
        assert_eq!(first(&search, text), "2024-03-12", "{text}");
    }
    for text in [
        "10.12.10.11",
        "12-03-24-1",
        "12-03-24\u{2013}1",
        "1\u{2013}12-03-24",
    ] {
        assert_eq!(first(&search, text), "", "{text}");
    }
}

#[test]
fn a_single_date_can_be_in_the_future() {
    let languages = Languages::of_codes("en").unwrap();
    let read = |text, order: &str| {
        let date = depaper_dates::read(text, order.parse().unwrap(), &languages);
        date.map(|date| date.to_string()).unwrap_or_default()
    };
    for (text, order, expected) in [
        ("03.04.2021", "DMY", "2021-04-03"),
        (" 03/04/2021 ", "MDY", "2021-03-04"),
        ("3 April 2021", "DMY", "2021-04-03"),
        ("2031-04-03", "DMY", "2031-04-03"),
        ("01.02.63", "DMY", "2063-02-01"),
        ("31.02.2021", "DMY", ""),
        ("03.04.2021 and more", "DMY", ""),
        ("3 avril 2021", "DMY", ""),
        ("", "DMY", ""),
    ] {
        assert_eq!(read(text, order), expected, "{text}");
    }
}

#[test]
fn an_order_has_each_letter_once() {
    assert_eq!("dmy".parse(), Ok(DateOrder::DMY));
    assert_eq!("YMD".parse::<DateOrder>().unwrap().to_string(), "YMD");
    for text in ["", "DM", "DMM", "DMYY", "DD.MM.YYYY"] {
        assert!(text.parse::<DateOrder>().is_err(), "{text}");
    }
}

/// The time grows with the length of a text, also if everything in it could begin a date.
#[test]
fn a_long_text_does_not_take_long() {
    let search = search("DMY", "en");
    for part in [
        "1.2.",
        "3 ",
        "may ",
        "1. april ",
        "a",
        "9",
        " ",
        "1/",
        "april-",
    ] {
        let text = part.repeat((1 << 20) / part.len());
        let start = Instant::now();
        assert_eq!(first(&search, &text), "", "{part}");
        assert!(start.elapsed() < Duration::from_secs(30), "{part}");
    }
    let text = "word ".repeat(10_000) + "03.04.2021";
    assert_eq!(search.find(&text, TODAY, || true).next(), None);
}

#[test]
fn the_date_of_a_letter_has_priority() {
    let prefixes = [
        ["", "", ""],
        [
            "Patientin: Kim Ahrend, geb. 14.09.1980",
            "Patient: Kim Ahrend, date of birth 14/09/1980",
            "Patiente : Kim Ahrend, née le 14/09/1980",
        ],
        [
            "Ihre Bestellung vom 02.02.2024",
            "Your order of 2 February 2024",
            "Votre commande du 2 février 2024",
        ],
        [
            "Hinweis nach Verordnung (EU) 2016/679 vom 27. April 2016",
            "Notice under the Act of 27 April 2016",
            "Avis selon la loi du 27 avril 2016",
        ],
        [
            "Tel. 03.04.05 Fax 03.04.06",
            "Phone 03.04.05 Fax 03.04.06",
            "Tél. 03.20.12.10.11",
        ],
        [
            "Formular Version 1.2.21",
            "Form version 1.2.21",
            "Formulaire version 1.2.21",
        ],
        [
            "IBAN DE12 1003 0400 0512 1021 00, BLZ 100-20-30",
            "Sort code 12-03-04, account 12345678",
            "IBAN FR76 3000 4000 0312 3456 7890 143, RIB 12-03-04",
        ],
        [
            "Größen 10/12/14, Preise 1.50 / 2.30 / 3.10",
            "Sizes 10/12/14, prices 1.50 / 2.30 / 3.10",
            "Tailles 10/12/14, prix 1.50 / 2.30 / 3.10",
        ],
        [
            "Es gelten 2.1.10 und 3.4.12 der Bedingungen",
            "Sections 2.1.10 and 3.4.12 of the terms apply",
            "Les articles 2.1.10 et 3.4.12 s'appliquent",
        ],
        [
            "Mo-Fr 08.30-12.00 Uhr, Do 14.00-18.30",
            "Mon-Fri 08.30-12.00, Thu 14.00-18.30",
            "Lu-Ve 08.30-12.00, Je 14.00-18.30",
        ],
        [
            "Aktenzeichen 12/3/21",
            "File no. 12/3/21",
            "Dossier n° 12/3/21",
        ],
        [
            "Gesendet von 10.12.10.11",
            "Sent from 10.12.10.11",
            "Envoyé depuis 10.12.10.11",
        ],
        [
            "Zahlbar bis 15.01.27",
            "Payable by 15/01/27",
            "À payer avant le 15/01/27",
        ],
        [
            "Rechnung RE-2023-10-5",
            "Invoice INV-2023-10-5",
            "Facture FA-2023-10-5",
        ],
        [
            "Abrechnung Februar 2024",
            "Statement for February 2024",
            "Relevé de février 2024",
        ],
        [
            "Zeitraum 01.02.24-29.02.24",
            "Period 01/02/24-29/02/24",
            "Période 01/02/24-29/02/24",
        ],
    ];
    let dates = [
        "Norderau, den 12.03.2024",
        "Date: 12 March 2024",
        "Norvallon, le 12 mars 2024",
    ];
    let mut correct = 0;
    for (index, language) in ["de", "en", "fr"].into_iter().enumerate() {
        let search = search("DMY", language);
        for prefix in prefixes {
            let text = format!(
                "Example\nMain Street\n{}\n{}\nInvoice\nPay by 26.03.2024",
                prefix[index], dates[index]
            );
            if search.letter_date(&text, TODAY, || false) == Some(date!(2024 - 03 - 12)) {
                correct += 1;
            }
        }
    }
    assert!(correct >= 40, "{correct} of 48");
    assert_eq!(
        search("DMY", "en").letter_date("File 01.01.2020\n03.04.2021  ", TODAY, || false),
        Some(date!(2021 - 04 - 03))
    );
    let search = search("DMY", "en");
    assert_eq!(
        search.letter_date("Order 03.04.2021, Date: 05.06.2022", TODAY, || false),
        Some(date!(2022 - 06 - 05))
    );
    for text in [
        "Order 03.04.2021, delivery 05.06.2022",
        "Birthday 03.04.2021",
        "03.04.2021 and 01.01.2020",
    ] {
        assert_eq!(
            search.letter_date(text, TODAY, || false),
            Some(date!(2021 - 04 - 03))
        );
    }
}
