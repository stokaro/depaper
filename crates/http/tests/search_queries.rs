//! The checks of #133, #134 and #136: queries over HTTP, as users write them.

mod common;

use std::time::{Duration, Instant};

use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User, insert, mark};
use depaper_core::Date;
use depaper_database::System;
use jiff::Timestamp;
use jiff::civil::{self, date};
use jiff::tz::TimeZone;
use serde_json::{Value, json};

async fn server(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

fn document(title: &str, text: &str) -> NewDocument {
    let file = NewFile {
        text: text.into(),
        ..Default::default()
    };
    NewDocument {
        file,
        ..NewDocument::titled(title)
    }
}

async fn ask(user: &User<'_>, query: &str) -> Answer {
    let address = url::form_urlencoded::Serializer::new(String::from("/api/documents/?"))
        .append_pair("query", query)
        .finish();
    user.get(&address).await
}

/// The titles of the found documents, the best one first.
async fn found(user: &User<'_>, query: &str) -> Vec<String> {
    titles(ask(user, query).await.ok())
}

fn titles(list: &Value) -> Vec<String> {
    let documents = list["results"].as_array().unwrap().iter();
    let titles = documents.map(|document| document["title"].as_str().unwrap().into());
    titles.collect()
}

/// The texts of a refused query.
async fn problems(user: &User<'_>, query: &str) -> Vec<String> {
    let answer = ask(user, query).await;
    answer.wrong(&["query"]);
    serde_json::from_value(answer.json["query"].clone()).unwrap()
}

async fn label(user: &User<'_>, path: &str, name: &str) -> i64 {
    let label = user.create(path, json!({ "name": name })).await;
    label["id"].as_i64().unwrap()
}

#[tokio::test]
async fn operators_fields_phrases_and_wildcards() {
    let server = server(&[]).await;
    let admin = server.superuser("admin").await;
    let bills = label(&admin, "/api/tags/", "bills").await;
    let unpaid = label(&admin, "/api/tags/", "unpaid").await;
    let database = &server.test.database;
    let (a, b, c) = ("water-invoice", "power-invoice", "fox");
    for (title, text, tags) in [
        (
            a,
            "An invoice from Acme for water with one secret",
            vec![bills, unpaid],
        ),
        (b, "An invoice for power at the usual price", vec![bills]),
        (c, "the quick brown fox jumps over the lazy dog", vec![]),
    ] {
        let document = NewDocument {
            tags,
            ..document(title, text)
        };
        document.insert(database).await;
    }
    for (query, expected) in [
        ("invoice NOT secret", &[b][..]),
        ("invoice or fox", &[]),
        ("invoice OR fox", &[a, b, c]),
        ("\"quick fox\"~2", &[c]),
        ("\"quick fox\"~1", &[]),
        ("\"brown quick\"", &[]),
        ("tag:bills,unpaid", &[a]),
        ("tag:(bills OR unpaid)", &[a, b]),
        ("NOT tag:*", &[c]),
        ("*voice", &[a, b]),
        ("inv*", &[a, b]),
        ("[fd]ox*", &[c]),
        ("invoices*", &[a, b]),
        ("tag:unpaid", &[a]),
        ("-tag:unpaid", &[a]),
        ("+tag:unpaid", &[a]),
        ("Title:invoice", &[]),
        ("title: invoice", &[]),
        ("owner:admin", &[]),
        ("\"quick brown", &[c]),
        ("(((fox", &[c]),
        ("invoice AND", &[]),
        // Brackets that somebody copied from a text.
        ("invoice [secret]", &[a]),
    ] {
        let mut found = found(&admin, query).await;
        found.sort_unstable_by_key(|title| [a, b, c].iter().position(|name| name == title));
        assert_eq!(found, expected, "{query}");
    }
    assert_eq!(found(&admin, "invoice ANDMAYBE secret").await, [a, b]);
    assert_eq!(found(&admin, "invoice ANDMAYBE usual").await, [b, a]);

    let problems = problems(&admin, "title:[a to b] asn:abc").await;
    assert_eq!(problems.len(), 2);
    assert!(problems[0].starts_with("title: \"[a to b]\" "));
    assert!(problems[1].starts_with("asn: \"abc\" "));

    for query in [
        format!("{}fox", "NOT ".repeat(300)),
        format!("{}fox{}", "(".repeat(100), ")".repeat(100)),
    ] {
        let start = Instant::now();
        assert_eq!(found(&admin, &query).await, [c]);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

fn stored(day: civil::Date) -> Date {
    let month = u8::try_from(day.month()).unwrap().try_into().unwrap();
    let number = day.day().unsigned_abs();
    Date::from_calendar_date(day.year().into(), month, number).unwrap()
}

fn today() -> civil::Date {
    Timestamp::now().to_zoned_datetime(TimeZone::UTC).date()
}

#[tokio::test]
async fn dates_relative_dates_and_numbers() {
    // The test begins again if a day ends meanwhile.
    loop {
        let today = today();
        check_dates(today).await;
        if today == self::today() {
            break;
        }
    }
}

async fn check_dates(today: civil::Date) {
    let server = server(&[]).await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let mut last = 0;
    for (title, day, number) in [
        ("march", date(2005, 3, 4), Some(100)),
        ("august", date(2005, 8, 20), Some(200)),
        ("last", date(2009, 12, 31), Some(150)),
        ("leap", date(2024, 2, 29), None),
        ("yesterday", today.yesterday().unwrap(), None),
        ("today", today, None),
        ("tomorrow", today.tomorrow().unwrap(), None),
    ] {
        let document = NewDocument {
            created: stored(day),
            archive_serial_number: number,
            ..document(title, "Something")
        };
        last = document.insert(database).await;
    }
    for _ in 0..2 {
        for (query, expected) in [
            ("created:2005", &["august", "march"][..]),
            ("created:2005-03", &["march"]),
            ("created:2024-02-29", &["leap"]),
            ("created:today", &["today"]),
            ("created:yesterday", &["yesterday"]),
            ("created:tomorrow", &["tomorrow"]),
            ("created:[2005 to 2009]", &["last", "august", "march"]),
            ("created:{2005-03-04 to 2005-08-20}", &["august", "march"]),
            ("created:[2005-08-20 to 2005-03-04]", &["august", "march"]),
            ("created:[-1 week to now]", &["today", "yesterday"]),
            ("created:[now to +2 days]", &["tomorrow", "today"]),
            ("created:[to 2005-08-20]", &["august", "march"]),
            ("created:[2005-08 to 2005]", &["august"]),
            ("created:[2005 to 2005-03]", &["march"]),
            ("created:[august to march 2006]", &["august"]),
            ("created:[december to january 2010]", &["last"]),
            ("created:\"2005 mar 4\"", &["march"]),
            ("created:august,2005", &["august"]),
            ("created:\"december 2009\"", &["last"]),
            ("created:\"December 31, 2009\"", &["last"]),
            ("asn:{100 to 200]", &["last", "august"]),
            ("asn:[100 to 200}", &["last", "march"]),
            ("asn:[150 to]", &["last", "august"]),
            ("asn:100", &["march"]),
            ("asn:*", &["last", "august", "march"]),
            ("asn:[200 to 100]", &[]),
        ] {
            // The dates give the order, because all scores are the same.
            assert_eq!(found(&admin, query).await, expected, "{query}");
        }
        // A new title gives the document a new entry in the index.
        for title in ["another", "tomorrow"] {
            let path = format!("/api/documents/{last}/");
            admin
                .send("PATCH", &path, json!({ "title": title }))
                .await
                .ok();
            assert_eq!(found(&admin, "created:tomorrow").await, [title]);
        }
    }
    for (query, starts) in [
        ("created:2023-02-29", &["created: \"2023-02-29\" "][..]),
        ("asn:abc", &["asn: \"abc\" "]),
        (
            "created:foo asn:abc",
            &["created: \"foo\" ", "asn: \"abc\" "],
        ),
        (
            "created:december 2026",
            &["created: Write quotes around several words: created:\"december 2026\"."],
        ),
        ("created:[2005 to 2009", &["created: The range "]),
        ("asn:-5", &["asn: \"-5\" "]),
    ] {
        let problems = problems(&admin, query).await;
        let mut pairs = problems.iter().zip(starts);
        let is_right = pairs.all(|(problem, start)| problem.starts_with(start));
        assert!(is_right && problems.len() == starts.len(), "{problems:?}");
    }
}

#[tokio::test]
async fn a_day_begins_in_the_zone_of_the_server() {
    let added = "2025-03-05T02:00:00Z".parse::<Timestamp>().unwrap();
    let new = || NewDocument {
        added_at: added.as_microsecond(),
        ..document("Night", "Something")
    };
    for (zone, day, other) in [
        ("America/New_York", "2025-03-04", "2025-03-05"),
        ("UTC", "2025-03-05", "2025-03-04"),
    ] {
        let server = server(&[("PAPERLESS_TIME_ZONE", zone)]).await;
        let admin = server.superuser("admin").await;
        new().insert(&server.test.database).await;
        assert_eq!(found(&admin, &format!("added:{day}")).await, ["Night"]);
        assert!(found(&admin, &format!("added:{other}")).await.is_empty());
        // The end of a range is the end of its last day.
        let range = format!("added:[2025-03-01 to {day}]");
        assert_eq!(found(&admin, &range).await, ["Night"]);
        let exact = "added:\"2025-03-05T02:00:00Z\"";
        assert_eq!(found(&admin, exact).await, ["Night"]);
    }
}

#[tokio::test]
async fn word_forms_accents_and_asian_scripts() {
    let server = server(&[]).await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    for (title, text) in [
        ("One", "The organization runs copies"),
        ("Two", "Résumé Straße"),
        ("Three", "東京都の報告書です"),
    ] {
        document(title, text).insert(database).await;
    }
    for (query, expected) in [
        ("organizations", &["One"][..]),
        ("copy", &["One"]),
        ("running", &["One"]),
        ("resume", &["Two"]),
        ("strasse", &["Two"]),
        ("東京", &["Three"]),
        ("報告", &["Three"]),
        ("大阪", &[]),
    ] {
        assert_eq!(found(&admin, query).await, expected, "{query}");
    }
    let others = found(&admin, "NOT 大阪").await;
    assert!(others.contains(&"Three".into()), "{others:?}");
}

const THRESHOLD: &str = "PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD";

#[tokio::test]
async fn a_typing_error_is_no_problem_with_the_threshold() {
    for variables in [&[][..], &[(THRESHOLD, "0.5")]] {
        let is_tolerant = !variables.is_empty();
        let server = server(variables).await;
        let admin = server.superuser("admin").await;
        let database = &server.test.database;
        document("Paper", "An invoice from Acme")
            .insert(database)
            .await;
        let animal = document("Animal", "Something").insert(database).await;
        let note = [
            ("document_id", animal.into()),
            ("created_at", 1.into()),
            ("format", "plain".into()),
            ("content", "a zebra".into()),
        ];
        let mut connection = database.connection().await.unwrap();
        insert(&mut connection, "depaper_notes", note).await;
        mark(&mut connection, animal).await;
        drop(connection);

        let expected = if is_tolerant { &["Paper"][..] } else { &[] };
        for query in ["invoce", "ivnoice", "\"invoce frm\"", "title:papre"] {
            assert_eq!(found(&admin, query).await, expected, "{query}");
        }
        assert_eq!(found(&admin, "notes:zebra").await, ["Animal"]);
        assert!(found(&admin, "notes:zebre").await.is_empty());
        assert_eq!(found(&admin, "NOT invoce").await.len(), 2);
        assert_eq!(found(&admin, "NOT invoice").await, ["Animal"]);
    }
}

/// Weak documents are missing only in lists in the order of the scores.
#[tokio::test]
async fn the_threshold_leaves_out_weak_documents() {
    let server = server(&[(THRESHOLD, "0.5")]).await;
    let admin = server.superuser("admin").await;
    let tag = label(&admin, "/api/tags/", "Animals").await;
    let database = &server.test.database;
    for number in 0..40 {
        document(&format!("Letter {number}"), "Nothing to see")
            .insert(database)
            .await;
    }
    for (title, text) in [
        ("Walrus", "One walrus and another walrus"),
        ("Walrsu", "Only a typing error"),
    ] {
        let document = NewDocument {
            tags: vec![tag],
            ..document(title, text)
        };
        document.insert(database).await;
    }
    let list = async |query: &str| {
        let address = format!("/api/documents/?include_selection_data=true&{query}");
        let list = admin.get(&address).await.ok().clone();
        let titles = titles(&list);
        let count = &list["selection_data"]["selected_tags"][0]["document_count"];
        assert_eq!(list["count"], titles.len(), "{query}");
        assert_eq!(*count, titles.len(), "{query}");
        titles
    };
    let strong = ["Walrus"];
    for query in [
        "query=walrus",
        "query=walrus&ordering=-score",
        "query=walrus&ordering=score",
        "query=walrus&ordering=",
    ] {
        assert_eq!(list(query).await, strong, "{query}");
    }
    let all = ["Walrsu", "Walrus"];
    for query in ["query=walrus&ordering=title", "query=walrsu&ordering=title"] {
        assert_eq!(list(query).await, all, "{query}");
    }
    // Alone, the document with the typing error is the best one.
    assert_eq!(list("query=walrsu").await, ["Walrsu"]);
    assert_eq!(list("query=walrxs").await.len(), 2);

    // An operation for the whole list has the documents that the list shows.
    for (filters, expected) in [
        (json!({ "query": "walrus" }), 1),
        (json!({ "query": "walrus", "ordering": "-score" }), 1),
        (json!({ "query": "walrus", "ordering": "title" }), 2),
    ] {
        let json = json!({ "all": true, "filters": filters });
        let path = "/api/documents/selection_data/";
        let counts = admin.send("POST", path, json).await.ok().clone();
        let count = &counts["selected_tags"][0]["document_count"];
        assert_eq!(*count, expected, "{filters}");
    }
}

/// `text` has few different scores, so only a high value leaves documents out.
#[tokio::test]
async fn the_threshold_counts_for_all_kinds_of_search() {
    for (threshold, expected) in [("0.5", 2), ("0.99", 1), ("7", 1), ("0", 2), ("-1", 2)] {
        let server = server(&[(THRESHOLD, threshold)]).await;
        let admin = server.superuser("admin").await;
        let database = &server.test.database;
        for number in 0..10 {
            document(&format!("Letter {number}"), "Nothing")
                .insert(database)
                .await;
        }
        document("Pelican", "A pelican").insert(database).await;
        document("Other", "A pelican").insert(database).await;
        let list = admin.get("/api/documents/?text=pelican").await.ok().clone();
        assert_eq!(list["count"], expected, "{threshold}");
        let list = admin.get("/api/documents/?title_search=pelican").await;
        assert_eq!(titles(list.ok()), ["Pelican"], "{threshold}");
    }
}
