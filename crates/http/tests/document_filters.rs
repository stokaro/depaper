//! The parameters of the document list, and the counts of a selection: the
//! checks of #33. The filters themselves have their tests in
//! `crates/core/tests/document_filters.rs`, on every system.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, User, insert};
use depaper_core::{Date, Month};
use depaper_database::System;
use serde_json::{Value, json};
use url::form_urlencoded;

const COUNTS: &str = "/api/documents/selection_data/";

async fn server() -> Server {
    let zone = [("PAPERLESS_TIME_ZONE", "Europe/Berlin")];
    Server::with(TestDatabase::create(System::Sqlite).await, &zone).await
}

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

/// The IDs in their order.
async fn found(user: &User<'_>, query: &str) -> Vec<i64> {
    let list = user.get(&format!("/api/documents/?{query}")).await;
    list.ok();
    list.ids()
}

/// Two documents. The first one has everything that a filter can ask for.
struct Archive {
    one: i64,
    two: i64,
    ids: Value,
}

async fn fill(server: &Server, admin: &User<'_>) -> Archive {
    let label = async |path: &str, name: &str| {
        let json = json!({ "name": name, "owner": null });
        let label = admin.create(&format!("/api/{path}/"), json).await;
        label["id"].as_i64().unwrap()
    };
    let bank = label("correspondents", "Bank").await;
    let letter = label("document_types", "Letter").await;
    let (tax, paid) = (label("tags", "Tax").await, label("tags", "Paid").await);
    let inbox = json!({ "name": "New", "owner": null, "is_inbox_tag": true });
    let inbox = admin.create("/api/tags/", inbox).await["id"]
        .as_i64()
        .unwrap();
    let database = &server.test.database;
    let mut connection = database.connection().await.unwrap();
    let names = |name: &'static str| {
        [
            ("id", 1.into()),
            ("name", name.into()),
            ("name_sort", name.to_lowercase().into()),
            ("name_fold", name.to_lowercase().into()),
        ]
    };
    let path = [
        ("path", "x".into()),
        ("match_text", "".into()),
        ("match_algorithm", 0.into()),
        ("match_ignores_case", true.into()),
    ];
    let path = names("Shelf").into_iter().chain(path);
    insert(&mut connection, "depaper_storage_paths", path).await;
    let field = [("data_type", "string".into()), ("created_at", 0.into())];
    let field = names("Reference").into_iter().chain(field);
    insert(&mut connection, "depaper_custom_fields", field).await;

    // Half an hour after midnight in Berlin, and still 2019 in UTC.
    let added_at = 1_577_835_000_000_000;
    let file = NewFile {
        text: "Water and power".into(),
        checksum: Some("aa11".into()),
        mime_type: "image/png".into(),
        original_name: Some("Photo-7.png".into()),
        page_count: Some(3),
        ..Default::default()
    };
    let one = NewDocument {
        created: date(2020, Month::February, 3),
        added_at,
        owner: Some(admin.id),
        correspondent: Some(bank),
        document_type: Some(letter),
        storage_path: Some(1),
        tags: vec![tax, paid, inbox],
        archive_serial_number: Some(70),
        file: file.clone(),
        ..NewDocument::titled("Invoice")
    };
    let one = one.insert(database).await;
    let two = NewDocument {
        created: date(2021, Month::May, 6),
        added_at: 1_625_000_000_000_000,
        ..NewDocument::titled("Report")
    };
    let two = two.insert(database).await;
    let value = [
        ("document_id", one.into()),
        ("field_id", 1.into()),
        ("added_at", 0.into()),
        ("is_empty", false.into()),
        ("text_value", "R-15".into()),
        ("text_fold", "r-15".into()),
    ];
    insert(&mut connection, "depaper_custom_field_values", value).await;
    Archive {
        one,
        two,
        ids: json!({ "bank": bank, "letter": letter, "tax": tax, "paid": paid, "inbox": inbox }),
    }
}

#[tokio::test]
async fn a_text_has_a_limit_and_no_spaces_around_it() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, .. } = fill(&server, &admin).await;
    for name in [
        "title__icontains",
        "title__iexact",
        "correspondent__name__icontains",
        "title_content",
        "search",
        "custom_fields__icontains",
    ] {
        let value = match name {
            "correspondent__name__icontains" => "bank",
            "custom_fields__icontains" => "r-15",
            _ => "invoice",
        };
        let query = format!("{name}=%20{value}+%09");
        assert_eq!(found(&admin, &query).await, [one], "{query}");
        let query = format!("{name}=+%20");
        assert_eq!(found(&admin, &query).await, [two, one], "{query}");
        let long = format!("/api/documents/?{name}={}", "x".repeat(1001));
        let answer = admin.get(&long).await;
        answer.wrong(&[name]);
        assert!(answer.text.contains("1000 characters"), "{}", answer.text);
    }
    let words = |count| {
        (0..count)
            .map(|word| format!("{word}+"))
            .collect::<String>()
    };
    let search = |count| format!("/api/documents/?search={}", words(count));
    admin.get(&search(20)).await.ok();
    let answer = admin.get(&search(21)).await;
    answer.wrong(&["search"]);
    assert!(answer.text.contains("20 words"), "{}", answer.text);
}

#[tokio::test]
async fn each_parameter_reaches_its_filter() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, ids } = fill(&server, &admin).await;
    let (bank, tax, paid) = (&ids["bank"], &ids["tax"], &ids["paid"]);
    let letter = &ids["letter"];
    let owner = admin.id;
    let mut of_one = vec![
        format!("id={one}"),
        format!("id__in={one},"),
        "search=power+bank+invoice".into(),
        "title_content=water".into(),
        "correspondent__isnull=false".into(),
        "document_type__isnull=0".into(),
        "storage_path__isnull=False".into(),
        "owner__isnull=FALSE".into(),
        format!("correspondent__id={bank}"),
        format!("correspondent__id__in={bank},99"),
        format!("document_type__id={letter}"),
        format!("document_type__id__in={letter}"),
        "storage_path__id=1".into(),
        "storage_path__id__in=1".into(),
        format!("owner__id={owner}"),
        format!("owner__id__in={owner}"),
        format!("tags__id={tax}"),
        format!("tags__id__in={tax},99"),
        format!("tags__id__all={tax},{paid}"),
        "is_tagged=true".into(),
        "is_in_inbox=true".into(),
        "has_custom_fields=1".into(),
        "custom_fields__id__in=1,9".into(),
        "custom_fields__id__all=1".into(),
        "custom_fields__icontains=R-1".into(),
        "archive_serial_number=70".into(),
        "archive_serial_number__isnull=false".into(),
        "archive_serial_number__gt=69".into(),
        "archive_serial_number__gte=70".into(),
        "archive_serial_number__lt=71".into(),
        "archive_serial_number__lte=70".into(),
        "mime_type=image".into(),
        "created__year=2020".into(),
        "created__month=2".into(),
        "created__day=3".into(),
        "created__date__gte=2020-02-03&created__date__lte=2020-02-03".into(),
        "created__gte=2020-02-03&created__lte=2020-02-03".into(),
        "created__date__lt=2020-02-04".into(),
        "created__lt=2020-02-04".into(),
    ];
    for (name, [start, end, part, whole]) in [
        ("title", ["INV", "VOICE", "voi", "invoice"]),
        ("original_filename", ["pho", "png", "-7", "photo-7.PNG"]),
        ("checksum", ["aa", "11", "a1", "AA11"]),
        ("content", ["water", "power", "AND", "water and power"]),
        ("correspondent__name", ["ba", "nk", "an", "bank"]),
        ("document_type__name", ["let", "ter", "ett", "letter"]),
        ("storage_path__name", ["sh", "elf", "hel", "shelf"]),
        ("tags__name", ["ta", "ax", "a", "TAX"]),
    ] {
        of_one.push(format!("{name}__istartswith={start}"));
        of_one.push(format!("{name}__iendswith={end}"));
        of_one.push(format!("{name}__icontains={part}"));
        of_one.push(format!("{name}__iexact={whole}"));
    }
    // The helper sets both times to the same value. In Berlin it is 2020.
    for name in ["added", "modified"] {
        let limits = "gte=2020-01-01T00:00:00%2B01:00";
        let end = "lte=2020-01-01T01:00:00%2B01:00";
        of_one.extend([
            format!("{name}__year=2020"),
            format!("{name}__month=1"),
            format!("{name}__day=1"),
            format!("{name}__date__gte=2020-01-01&{name}__date__lte=2020-01-01"),
            format!("{name}__date__gt=2019-12-31&{name}__date__lt=2020-01-02"),
            format!("{name}__{limits}&{name}__{end}"),
            format!("{name}__gt=2020-01-01&{name}__lt=2020-01-01T01:00:00.000001"),
        ]);
    }
    for query in of_one {
        let query = query.replace(' ', "+");
        assert_eq!(found(&admin, &query).await, [one], "{query}");
    }
    for query in [
        "correspondent__isnull=true".to_owned(),
        "document_type__isnull=true".into(),
        "storage_path__isnull=true".into(),
        "owner__isnull=true".into(),
        format!("correspondent__id__none={bank}"),
        format!("document_type__id__none={letter}"),
        "storage_path__id__none=1".into(),
        format!("owner__id__none={owner}"),
        format!("tags__id__none={tax}"),
        "is_tagged=false".into(),
        "is_in_inbox=false".into(),
        "has_custom_fields=false".into(),
        "custom_fields__id__none=1".into(),
        "archive_serial_number__isnull=true".into(),
        "created__gt=2020-02-03".into(),
        "created__date__gt=2020-02-03".into(),
        "added__gt=2020-01-01T01:00:00".into(),
        "modified__date__gt=2020-01-01".into(),
    ] {
        assert_eq!(found(&admin, &query).await, [two], "{query}");
    }
    for query in [
        "has_duplicates=true".to_owned(),
        format!("shared_by__id={owner}"),
        format!("is_tagged=true&correspondent__id__none={bank}"),
        "created__year=99999".into(),
        "added__year=2019".into(),
        "id__in=,".into(),
    ] {
        assert_eq!(found(&admin, &query).await, [0; 0], "{query}");
    }
}

#[tokio::test]
async fn an_unknown_filter_is_ignored_and_an_unreadable_one_refused() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, ids } = fill(&server, &admin).await;
    let tax = &ids["tax"];
    for query in [
        "title=Invoice".to_owned(),
        "title__contains=Inv".into(),
        "created=2020-02-03".into(),
        "nope=1".into(),
        "is_tagged=yes".into(),
        "is_in_inbox=TRUE".into(),
        "is_in_inbox=1".into(),
        "title__icontains=".into(),
        "tags__id=".into(),
        format!("tags__id__in={tax},x"),
        format!("tags__id__all={tax},x"),
        "tags__id__none=x".into(),
        "correspondent__id__none=x".into(),
        "custom_fields__id__in=x".into(),
        "custom_fields__id__all=x".into(),
        "custom_fields__id__none=x".into(),
    ] {
        assert_eq!(found(&admin, &query).await, [two, one], "{query}");
    }
    for (query, field) in [
        ("id=x", "id"),
        ("id__in=1,x", "id__in"),
        ("tags__id=x", "tags__id"),
        ("correspondent__id=abc", "correspondent__id"),
        ("owner__id__in=x", "owner__id__in"),
        // Without the filter, the list would have too many documents.
        ("tags__id__none=1,99999999999999999999", "tags__id__none"),
        ("tags__id__all=99999999999999999999", "tags__id__all"),
        (
            "correspondent__id__none=-99999999999999999999",
            "correspondent__id__none",
        ),
        ("archive_serial_number=abc", "archive_serial_number"),
        ("archive_serial_number__gt=1.5", "archive_serial_number__gt"),
        ("shared_by__id=abc", "shared_by__id"),
        ("created__gt=2020-02-03T00:00:00Z", "created__gt"),
        ("created__date__gt=2020-02-30", "created__date__gt"),
        ("created__year=abc", "created__year"),
        ("added__gt=yesterday", "added__gt"),
        // The plus sign is a space in an address.
        ("added__gt=2020-01-01T00:00:00+01:00", "added__gt"),
        (
            "modified__date__lt=2020-01-01T00:00:00Z",
            "modified__date__lt",
        ),
        // Depaper cannot do this yet. All documents would look like a result.
        ("more_like_id=1", "more_like_id"),
        ("custom_field_query=[]", "custom_field_query"),
        ("custom_field_query=x", "custom_field_query"),
        ("ordering=-custom_field_99", "ordering"),
        ("ordering=title,custom_field_x", "ordering"),
        ("ordering=custom_field_", "ordering"),
    ] {
        admin
            .get(&format!("/api/documents/?{query}"))
            .await
            .wrong(&[field]);
    }
}

/// `crates/core/tests/field_queries.rs` has the operators.
#[tokio::test]
async fn a_query_finds_values_of_custom_fields() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, .. } = fill(&server, &admin).await;
    let address = |query: &Value| {
        let mut address = form_urlencoded::Serializer::new(String::new());
        address.append_pair("custom_field_query", &query.to_string());
        address.finish()
    };
    for (query, expected) in [
        (json!(["Reference", "exact", "R-15"]), vec![one]),
        (json!([1, "icontains", "r-"]), vec![one]),
        (json!(["NOT", ["Reference", "exists", true]]), vec![two]),
    ] {
        assert_eq!(found(&admin, &address(&query)).await, expected, "{query}");
        let expects_one = expected == [one];
        // An operation for the whole list finds the same documents.
        let filters =
            json!({ "all": true, "filters": { "custom_field_query": query.to_string() } });
        let counts = admin.send("POST", COUNTS, filters).await;
        let counts = &counts.ok()["selected_custom_fields"];
        let expected = json!([{ "id": 1, "document_count": i64::from(expects_one) }]);
        assert_eq!(*counts, expected, "{query}");
    }
    assert_eq!(found(&admin, "custom_field_query=").await, [two, one]);

    let query = json!([
        "AND",
        [["Reference", "exists", true], ["Reference", "gt", 1]]
    ]);
    let answer = admin
        .get(&format!("/api/documents/?{}", address(&query)))
        .await;
    assert_eq!(answer.status, 400);
    let text = "A field of the type string does not have this operator.";
    let expected = json!({ "custom_field_query": { "1": { "1": { "1": [text] } } } });
    assert_eq!(answer.json, expected);
    for (order, expected) in [
        ("custom_field_1", [one, two]),
        ("-custom_field_1", [one, two]),
        ("-title,custom_field_1", [two, one]),
    ] {
        assert_eq!(found(&admin, &format!("ordering={order}")).await, expected);
    }
}

#[tokio::test]
async fn an_order_has_several_names() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, .. } = fill(&server, &admin).await;
    for (order, expected) in [
        ("", [two, one]),
        ("nope", [two, one]),
        ("created", [one, two]),
        ("-created", [two, one]),
        ("title", [one, two]),
        ("added", [one, two]),
        ("-modified", [two, one]),
        ("nope,-id", [two, one]),
        // The second document has none of these.
        ("correspondent__name", [one, two]),
        ("-correspondent__name", [one, two]),
        ("-document_type__name", [one, two]),
        ("-storage_path__name", [one, two]),
        ("-archive_serial_number", [one, two]),
        ("-owner", [one, two]),
        ("page_count", [two, one]),
        ("-page_count", [one, two]),
        ("num_notes,-id", [two, one]),
        ("%20-id%20", [two, one]),
    ] {
        let query = format!("ordering={order}");
        assert_eq!(found(&admin, &query).await, expected, "{order}");
    }
}

#[tokio::test]
async fn a_list_can_have_the_counts_of_all_pages() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { ids, .. } = fill(&server, &admin).await;
    let shop = admin.create("/api/correspondents/", json!({ "name": "Shop" }));
    let (bank, shop) = (&ids["bank"], &shop.await["id"]);
    let count = |id: &Value, count| json!({ "id": id, "document_count": count });
    let answer = admin
        .get("/api/documents/?include_selection_data=true&page_size=1")
        .await;
    let json = answer.ok();
    assert_eq!(json["count"], 2);
    let data = &json["selection_data"];
    assert_eq!(
        data["selected_correspondents"],
        json!([count(bank, 1), count(shop, 0)])
    );
    assert_eq!(data["selected_storage_paths"], json!([count(&json!(1), 1)]));
    assert_eq!(data["selected_custom_fields"], json!([count(&json!(1), 1)]));
    assert_eq!(data["selected_tags"].as_array().unwrap().len(), 3);
    let query = "include_selection_data=1&correspondent__isnull=true";
    let answer = admin.get(&format!("/api/documents/?{query}")).await;
    let data = &answer.ok()["selection_data"];
    assert_eq!(
        data["selected_correspondents"],
        json!([count(bank, 0), count(shop, 0)])
    );
    for query in ["", "?include_selection_data=false"] {
        let answer = admin.get(&format!("/api/documents/{query}")).await;
        assert!(answer.ok().get("selection_data").is_none());
    }
}

#[tokio::test]
async fn a_client_can_name_the_documents_to_count() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let Archive { one, two, ids } = fill(&server, &admin).await;
    // This user has a permission to look and none to add.
    let anna = server.user("anna", &["view_document", "view_tag"]).await;
    let count = async |user: &User<'_>, json: Value| {
        let answer = user.send("POST", COUNTS, json).await;
        let tags = answer.ok()["selected_tags"].as_array().unwrap().clone();
        let tax = tags.iter().find(|tag| tag["id"] == ids["tax"]);
        tax.unwrap()["document_count"].as_i64().unwrap()
    };
    assert_eq!(count(&admin, json!({ "documents": [one, two] })).await, 1);
    assert_eq!(count(&admin, json!({ "documents": [two] })).await, 0);
    assert_eq!(count(&admin, json!({ "documents": [] })).await, 0);
    assert_eq!(count(&anna, json!({ "documents": [two] })).await, 0);
    // Nobody learns that a hidden document exists.
    let hidden = json!({ "documents": [one, two] });
    let hidden = anna.send("POST", COUNTS, hidden).await;
    hidden.wrong(&["documents"]);
    let unknown = json!({ "documents": [two, 4711] });
    assert_eq!(anna.send("POST", COUNTS, unknown).await.json, hidden.json);
    // `all` never contains a hidden document.
    assert_eq!(count(&anna, json!({ "all": true, "filters": {} })).await, 0);
    for (filters, excluded, expected) in [
        (json!({}), vec![], 1),
        (json!({}), vec![one], 0),
        (json!({ "title__icontains": "inv" }), vec![], 1),
        (json!({ "id": two }), vec![], 0),
        (json!({ "id__in": [one, two] }), vec![two], 1),
        (json!({ "is_tagged": true, "ordering": "id" }), vec![], 1),
    ] {
        let json = json!({ "all": true, "filters": filters, "excluded_documents": excluded });
        assert_eq!(count(&admin, json.clone()).await, expected, "{json}");
    }

    for (json, field) in [
        (json!({}), "non_field_errors"),
        (json!({ "all": false }), "non_field_errors"),
        (
            json!({ "documents": [one], "excluded_documents": [one] }),
            "non_field_errors",
        ),
        (json!({ "documents": null }), "documents"),
        (json!({ "documents": [one, one] }), "documents"),
        (json!({ "documents": [999] }), "documents"),
        // It could be a mistake in the name of the field.
        (json!({ "all": true }), "filters"),
        (json!({ "all": true, "filter": { "id": two } }), "filters"),
        (json!({ "all": true, "filters": null }), "filters"),
        (json!({ "all": true, "filters": "id=1" }), "filters"),
    ] {
        let answer = admin.send("POST", COUNTS, json).await;
        answer.wrong(&[field]);
    }
    // A mistake here would select documents that the client does not mean.
    for (name, value) in [
        ("nope", json!("x")),
        ("title", json!("Invoice")),
        ("page", json!(1)),
        ("tags__id__all", json!("abc")),
        ("tags__id__all", json!(["a"])),
        ("correspondent__id__none", json!("x")),
        ("is_tagged", json!("yes")),
        ("title__icontains", json!("")),
        ("title__icontains", json!(" ")),
        ("title__icontains", json!(null)),
        ("id", json!("abc")),
        ("text", json!(" ")),
        ("more_like_id", json!(1)),
    ] {
        let json = json!({ "all": true, "filters": { name: value } });
        let answer = admin.send("POST", COUNTS, json).await;
        answer.wrong(&[name]);
    }
    let nobody = server.user("nobody", &["add_document", "view_tag"]).await;
    let json = json!({ "all": true, "filters": {} });
    let answer = nobody.send("POST", COUNTS, json).await;
    answer.refused(403);
}

#[tokio::test]
async fn a_shared_document_is_found_by_its_owner() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document"]).await;
    let bert = server.user("bert", &["view_document"]).await;
    let new = NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let one = new.insert(&server.test.database).await;
    new.insert(&server.test.database).await;
    let query = format!("shared_by__id={}", anna.id);
    assert_eq!(found(&admin, &query).await, [0; 0]);
    let permissions = json!({ "set_permissions": common::grants(&[bert.id], &[]) });
    let path = format!("/api/documents/{one}/");
    admin.send("PATCH", &path, permissions).await.ok();
    for user in [&admin, &anna, &bert] {
        assert_eq!(found(user, &query).await, [one]);
    }
    let two = NewDocument {
        owner: Some(bert.id),
        ..Default::default()
    }
    .insert(&server.test.database)
    .await;
    let path = format!("/api/documents/{two}/");
    let other = server.user("other", &["view_document"]).await;
    admin
        .send(
            "PATCH",
            &path,
            json!({ "set_permissions": common::grants(&[other.id], &[]) }),
        )
        .await
        .ok();
    assert_eq!(found(&admin, &format!("{query},9999")).await, [one]);
    let both = format!("{query},{}", bert.id);
    assert_eq!(
        found(&admin, &format!("{both}&ordering=id")).await,
        [one, two]
    );
    assert_eq!(found(&anna, &both).await, [one]);
    assert_eq!(found(&other, &both).await, [two]);
}
