//! What a search tells about things that its user may not see. Two archives look the same to
//! this user, and only the hidden words are different. Each question must have the same answer
//! in both.

mod common;

use common::{NewDocument, Server, TestDatabase, User};
use depaper_database::System;
use serde_json::{Value, json};

/// The hidden words of one archive.
struct Secrets {
    label: &'static str,
    field: &'static str,
    note: &'static str,
    writer: &'static str,
    /// The name of a correspondent and of a tag, and the title of a document.
    name: &'static str,
}

const SECRETS: [Secrets; 2] = [
    Secrets {
        label: "policy gold",
        field: "Insurance",
        note: "Reminder zebra",
        writer: "alice",
        name: "harbor",
    },
    Secrets {
        label: "policy iron",
        field: "Pension",
        note: "Reminder otter",
        writer: "bob",
        name: "summit",
    },
];

/// The hidden words of the first archive, and a word that everybody can see.
const WORDS: [&str; 6] = ["gold", "insurance", "zebra", "alice", "harbor", "1312"];

/// The names that a query knows, and then names of the index. No query may know those.
const NAMES: [&str; 11] = [
    "custom_fields",
    "custom_fields.value",
    "custom_fields.name",
    "notes",
    "notes.user",
    "correspondent",
    "tag",
    "title",
    "choice_label",
    "custom_value",
    "whole_words",
];

/// `#` is a word, with or without the name of a field before it.
const FORMS: [&str; 6] = ["#", "\"policy #\"", "#*", "#~1", "NOT #", "policy OR #"];

fn queries() -> Vec<String> {
    let places = NAMES
        .iter()
        .map(|name| format!("{name}:"))
        .chain([String::new()]);
    let mut queries: Vec<_> = places
        .flat_map(|place| {
            FORMS.iter().flat_map(move |form| {
                let place = place.clone();
                WORDS.iter().map(move |word| {
                    // The name of a field stands directly before its value.
                    let (start, value) = match form.find(['#', '"']) {
                        Some(at) => form.split_at(at),
                        None => ("", *form),
                    };
                    format!("{start}{place}{}", value.replace('#', word))
                })
            })
        })
        .collect();
    queries.extend(["num_notes:1", "num_notes:[1 to]", "NOT num_notes:0", "*"].map(String::from));
    queries
}

async fn archive(secrets: &Secrets) -> Server {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let database = &server.test.database;
    for title in ["Policy", "Policy two", "Another one"] {
        NewDocument::titled(title).insert(database).await;
    }
    let writer = server.superuser(secrets.writer).await;
    let hidden = NewDocument {
        owner: Some(writer.id),
        ..NewDocument::titled(secrets.name)
    };
    hidden.insert(database).await;
    let field = async |name: &str, data_type: &str, extra: Value| {
        let field = json!({ "name": name, "data_type": data_type, "extra_data": extra });
        writer.create("/api/custom_fields/", field).await["id"].clone()
    };
    let choices = json!({ "select_options": [
        { "id": "a", "label": secrets.label }, { "id": "b", "label": "policy silver" }
    ] });
    let choice = field(secrets.field, "select", choices).await;
    let text = field("Number", "string", Value::Null).await;
    let named = json!({ "name": secrets.name });
    let correspondent = writer.create("/api/correspondents/", named.clone()).await["id"].clone();
    let tag = writer.create("/api/tags/", named).await["id"].clone();
    let first = json!({
        "custom_fields": [{ "field": choice, "value": "a" }, { "field": text, "value": "K-1312" }],
        "correspondent": correspondent,
        "tags": [tag],
    });
    let second = json!({ "custom_fields": [{ "field": choice, "value": "b" }] });
    for (id, change) in [(1, first), (2, second)] {
        writer
            .send("PATCH", &format!("/api/documents/{id}/"), change)
            .await
            .ok();
    }
    let note = json!({ "note": secrets.note });
    writer
        .send("POST", "/api/documents/1/notes/", note)
        .await
        .ok();
    server
}

/// What an answer shows. The times of the documents are different in each archive.
async fn answer(user: &User<'_>, query: &str) -> Value {
    let address = url::form_urlencoded::Serializer::new(String::from("/api/documents/?"))
        .append_pair("query", query)
        .finish();
    let answer = user.get(&address).await;
    let results = answer.json["results"].as_array().into_iter().flatten();
    let hits: Vec<_> = results
        .map(|document| json!([document["id"], document["__search_hit__"]]))
        .collect();
    json!([
        answer.status.as_u16(),
        answer.json["count"],
        hits,
        answer.json["query"]
    ])
}

/// The words that the server offers, and the objects that it finds everywhere.
async fn offers(user: &User<'_>, text: &str) -> [Value; 3] {
    let words = format!("/api/search/autocomplete/?limit=1000&term={text}");
    let objects = format!("/api/search/?query={text}");
    let titles = format!("{objects}&db_only=true");
    let answer = async |path: &str| {
        let answer = user.get(path).await;
        json!([answer.status.as_u16(), answer.json])
    };
    [
        answer(&words).await,
        answer(&objects).await,
        answer(&titles).await,
    ]
}

#[tokio::test]
async fn words_and_objects_for_a_beginning_tell_nothing_about_hidden_ones() {
    let archives = [archive(&SECRETS[0]).await, archive(&SECRETS[1]).await];
    let [one, other] = &archives;
    let rights = ["view_document"];
    let reader = [
        one.user("reader", &rights).await,
        other.user("reader", &rights).await,
    ];
    let hidden = SECRETS.iter().flat_map(|secrets| {
        let all = [
            secrets.label,
            secrets.field,
            secrets.note,
            secrets.writer,
            secrets.name,
        ];
        all.map(|text| text.rsplit(' ').next().unwrap().to_lowercase())
    });
    let words = hidden.chain(["policy", "another", "two", "1312"].map(String::from));
    // Each word, and each beginning of it.
    let beginnings = words.flat_map(|word| (1..=word.len()).map(move |end| word[..end].to_owned()));
    for beginning in beginnings {
        let answers = [
            offers(&reader[0], &beginning).await,
            offers(&reader[1], &beginning).await,
        ];
        assert_eq!(answers[0], answers[1], "{beginning}");
    }
    // The questions hit the right places: the reader gets the words of the visible titles, and
    // who may see everything also gets the hidden ones.
    let visible = offers(&reader[0], "pol").await;
    assert_eq!(visible[0], json!([200, ["policy"]]));
    assert_eq!(visible[1][1]["total"], 2);
    let boss = [one.superuser("boss").await, other.superuser("boss").await];
    let words = [
        offers(&boss[0], "harb").await,
        offers(&boss[1], "harb").await,
    ];
    assert_eq!(words[0][0], json!([200, ["harbor"]]));
    assert_eq!(words[0][1][1]["total"], 3);
    assert_eq!(words[1][0], json!([200, []]));
}

#[tokio::test]
async fn a_search_tells_nothing_about_hidden_words() {
    let archives = [archive(&SECRETS[0]).await, archive(&SECRETS[1]).await];
    let [one, other] = &archives;
    let rights = ["view_document"];
    let reader = [
        one.user("reader", &rights).await,
        other.user("reader", &rights).await,
    ];
    let rights = [
        "view_document",
        "view_customfield",
        "view_note",
        "view_user",
    ];
    let insider = [
        one.user("insider", &rights).await,
        other.user("insider", &rights).await,
    ];
    let (mut told, mut differences) = (Vec::new(), 0);
    for query in queries() {
        let [one, other] = &reader;
        let answers = [answer(one, &query).await, answer(other, &query).await];
        if answers[0] != answers[1] {
            told.push(format!("{query}: {} and {}", answers[0], answers[1]));
        }
    }
    assert!(
        told.is_empty(),
        "{} answers differ:\n{}",
        told.len(),
        told.join("\n")
    );
    // Without this, the test could look for the words in the wrong place.
    for query in [
        "custom_fields:gold",
        "custom_fields.name:pension",
        "notes:zebra",
        "notes.user:bob",
    ] {
        let [one, other] = &insider;
        differences += usize::from(answer(one, query).await != answer(other, query).await);
    }
    assert_eq!(differences, 4);
}
