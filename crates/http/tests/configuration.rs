//! The application configuration. The logo needs the program of the server, so
//! its checks are in `apps/depaper/tests/configuration.rs`.

mod common;

use common::{Server, TestDatabase, User, random_password};
use depaper_database::System;
use serde_json::{Value, json};

const LIST: &str = "/api/config/";
const ONE: &str = "/api/config/1/";
const MASK: &str = "**********";

async fn server_with(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

async fn change(user: &User<'_>, changes: Value) -> Value {
    user.send("PATCH", ONE, changes).await.ok().clone()
}

#[tokio::test]
async fn there_is_exactly_one_configuration() {
    let server = server_with(&[("PAPERLESS_OCR_PAGES", "1"), ("PAPERLESS_X", "secret")]).await;
    let anna = server.superuser("anna").await;
    let list = anna.get(LIST).await;
    let [configuration] = &list.ok().as_array().unwrap()[..] else {
        panic!("{}", list.text);
    };
    let configuration = configuration.as_object().unwrap();
    assert_eq!(configuration.len(), 47);
    for (name, value) in configuration {
        let expected = match name.as_str() {
            "id" => json!(1),
            // Only the names. A value can be a secret.
            "externally_configured_variables" => {
                json!(["PAPERLESS_OCR_PAGES", "PAPERLESS_SECRET_KEY", "PAPERLESS_X"])
            }
            _ => Value::Null,
        };
        assert_eq!(value, &expected, "{name}");
    }
    assert_eq!(anna.get(ONE).await.ok().as_object(), Some(configuration));

    anna.send("POST", LIST, json!({})).await.refused(405);
    anna.send("POST", ONE, json!({})).await.refused(405);
    for path in ["/api/config/2/", "/api/config/0/", "/api/config/x/"] {
        for method in ["GET", "PUT", "PATCH", "DELETE"] {
            let answer = anna.send(method, path, json!({ "pages": 2 })).await;
            assert_eq!(answer.status, 404, "{method} {path}");
        }
    }
    assert_eq!(anna.get(ONE).await.json["pages"], Value::Null);
}

#[tokio::test]
async fn each_method_needs_its_right() {
    let server = server_with(&[]).await;
    let name = |action: &str| format!("{action}_applicationconfiguration");
    let [view, change, delete] = ["view", "change", "delete"].map(name);
    let nobody = server.user("nobody", &[]).await;
    let reader = server.user("reader", &[&view]).await;
    let writer = server.user("writer", &[&change]).await;
    let remover = server.user("remover", &[&delete]).await;
    let new = json!({ "pages": 3 });
    for (user, method, status) in [
        (&nobody, "GET", 403),
        (&nobody, "PATCH", 403),
        (&nobody, "PUT", 403),
        (&nobody, "DELETE", 403),
        (&reader, "PATCH", 403),
        (&reader, "DELETE", 403),
        (&writer, "GET", 403),
        (&writer, "DELETE", 403),
        (&remover, "GET", 403),
        (&remover, "PATCH", 403),
    ] {
        let answer = user.send(method, ONE, new.clone()).await;
        assert_eq!(answer.status, status, "{} {method}", user.name);
    }
    server.get(LIST).send().await.refused(401);
    assert_eq!(reader.get(ONE).await.ok()["pages"], Value::Null);

    // The answer to a change must not show the rest either.
    let answer = writer.send("PATCH", ONE, new).await;
    assert_eq!(answer.ok(), &json!({ "id": 1 }));
    assert_eq!(reader.get(ONE).await.ok()["pages"], 3);
    assert_eq!(remover.delete(ONE).await.status, 204);
    assert_eq!(reader.get(ONE).await.ok()["pages"], Value::Null);
}

#[tokio::test]
async fn a_client_can_send_the_complete_object_back() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    let secret = random_password();
    let values = json!({
        "user_args": "{\"optimize\": 1}",
        "barcode_tag_mapping": "{\"TAG:(.*)\": \"\\\\g<1>\"}",
        "llm_api_key": secret,
        "output_type": "pdfa-2",
        "pages": 2,
        "language": "deu+eng",
        "max_image_pixels": 1_500_000.5,
        "deskew": false,
        "app_title": "Archive & more",
        "barcode_upscale": 1.0,
        "llm_endpoint": "http://ai.example.test:11434/v1",
        "remote_ocr_mode": "workflow_only",
    });
    let saved = change(&anna, values.clone()).await;
    {
        use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
        let query = Query::select()
            .column(Alias::new("value"))
            .from(Alias::new("depaper_configuration"))
            .and_where(Expr::col(Alias::new("name")).eq("llm_api_key"))
            .take();
        let mut db = server.test.database.connection().await.unwrap();
        let (stored,): (String,) = db.fetch_one(&query).await.unwrap();
        assert!(stored.starts_with("sealed:1:") && !stored.contains(&secret));
    }
    server.test.archive.seal_configuration().await.unwrap();
    for (name, value) in values.as_object().unwrap() {
        let expected = if name == "llm_api_key" {
            &json!(MASK)
        } else {
            value
        };
        assert_eq!(&saved[name], expected, "{name}");
    }
    assert_eq!(anna.get(ONE).await.ok(), &saved);

    for method in ["PUT", "PATCH"] {
        let mut object = saved.clone();
        object["pages"] = json!(3);
        // These two belong to the server.
        object["id"] = json!(7);
        object["externally_configured_variables"] = json!([]);
        object["unknown"] = json!(true);
        let mut expected = saved.clone();
        expected["pages"] = json!(3);
        assert_eq!(anna.send(method, ONE, object).await.ok(), &expected);
        change(&anna, json!({ "pages": 2 })).await;
    }

    // Null and an empty text take a value away. `false` is a value.
    let nothing = json!({ "pages": null, "app_title": "", "llm_api_key": "" });
    let changed = change(&anna, nothing).await;
    for name in ["pages", "app_title", "llm_api_key"] {
        assert_eq!(changed[name], Value::Null, "{name}");
    }
    assert_eq!(changed["deskew"], false);
    assert_eq!(anna.delete(ONE).await.status, 204);
    let list = anna.get(LIST).await;
    let left = list.ok()[0].as_object().unwrap().iter();
    let left: Vec<_> = left.filter(|(_, value)| !value.is_null()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[tokio::test]
async fn a_wrong_value_changes_nothing() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    let long = "a".repeat(2000);
    let wrong = [
        ("pages", json!(0)),
        ("image_dpi", json!(1.5)),
        ("output_type", json!("docx")),
        ("rotate_pages_threshold", json!(-1)),
        ("barcode_upscale", json!(0.5)),
        ("deskew", json!("perhaps")),
        ("language", json!("../deu")),
        ("app_title", json!(long)),
        ("llm_model", json!(["a"])),
        ("llm_endpoint", json!("file:///etc/passwd")),
        ("remote_ocr_api_key", json!(long)),
        ("user_args", json!("{\"output_file\": \"/a\"}")),
        ("user_args", json!("[]")),
        ("barcode_tag_mapping", json!("{\"a\": 1}")),
        ("app_logo", json!("logo/a.png")),
        ("app_logo", json!("")),
    ];
    for (name, value) in wrong {
        let mut changes = json!({ "mode": "force" });
        changes[name] = value.clone();
        let answer = anna.send("PATCH", ONE, changes).await;
        assert_eq!(answer.status, 400, "{name}: {value}");
        let fields: Vec<_> = answer.json.as_object().unwrap().keys().collect();
        assert_eq!(fields, [name], "{}", answer.text);
        assert!(!answer.text.contains(&long), "{name}");
    }
    let both = anna.send("PATCH", ONE, json!({ "pages": 0, "mode": "a" }));
    assert_eq!(both.await.json.as_object().unwrap().len(), 2);
    assert_eq!(anna.get(ONE).await.json["mode"], Value::Null);
}

#[tokio::test]
async fn a_complete_change_needs_only_two_fields() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    change(&anna, json!({ "pages": 2, "user_args": "{}" })).await;
    let answer = anna.send("PUT", ONE, json!({ "pages": 3 })).await;
    assert_eq!(answer.status, 400);
    let missing: Vec<_> = answer.json.as_object().unwrap().keys().collect();
    assert_eq!(missing, ["barcode_tag_mapping", "user_args"]);
    let changes = json!({ "user_args": null, "barcode_tag_mapping": null });
    let changed = anna.send("PUT", ONE, changes).await;
    assert_eq!(changed.ok()["user_args"], Value::Null);
    assert_eq!(changed.json["pages"], 2);
}

#[tokio::test]
async fn a_form_can_change_the_configuration() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    let fields = [
        ("pages", "4"),
        ("deskew", "false"),
        ("rotate_pages", "true"),
        ("max_image_pixels", "2e6"),
        ("app_title", "A"),
    ];
    let changed = anna.request("PATCH", ONE).form(&fields).send().await;
    assert_eq!(changed.ok()["pages"], 4);
    assert_eq!(changed.json["deskew"], false);
    assert_eq!(changed.json["rotate_pages"], true);
    assert_eq!(changed.json["max_image_pixels"], 2_000_000.0);
    // An empty control takes the value away.
    let fields = [("pages", ""), ("deskew", ""), ("app_title", "")];
    let changed = anna.request("PATCH", ONE).form(&fields).send().await;
    for (name, _) in fields {
        assert_eq!(changed.ok()[name], Value::Null, "{name}");
    }
    assert_eq!(changed.json["rotate_pages"], true);
}

#[tokio::test]
async fn a_client_learns_the_kinds_of_the_settings() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    let answer = anna.request("OPTIONS", ONE).send().await;
    let fields = &answer.ok()["actions"]["PUT"];
    assert_eq!(fields["mode"]["type"], "choice", "{fields}");
    assert_eq!(fields["mode"]["choices"][1]["value"], "force");
    assert_eq!(fields["user_args"]["required"], true);
    assert_eq!(fields["max_image_pixels"]["type"], "float");
    assert_eq!(fields["app_logo"]["type"], "file upload");
    assert_eq!(fields["id"]["read_only"], true);
}
