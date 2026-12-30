//! The application configuration. The logo needs the program of the server, so
//! its checks are in `apps/depaper/tests/configuration.rs`.

mod common;

use common::{Server, TestDatabase, User, random_password};
use depaper_database::System;
use serde_json::{Value, json};

const LIST: &str = "/api/config/";
const ONE: &str = "/api/config/1/";
const MASK: &str = "**********";
const IN_USE: &str = "settings_in_use";

async fn server_with(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

async fn change(user: &User<'_>, changes: Value) -> Value {
    user.send("PATCH", ONE, changes).await.ok().clone()
}

#[tokio::test]
async fn remote_ocr_uses_the_same_approval_for_the_configuration_and_the_client() {
    let url = "https://ocr.example.org/base/";
    let key = random_password();
    let service = [
        ("PAPERLESS_REMOTE_OCR_ENGINE", "azureai"),
        ("PAPERLESS_REMOTE_OCR_ENDPOINT", url),
        ("PAPERLESS_REMOTE_OCR_API_KEY", key.as_str()),
        ("PAPERLESS_REMOTE_OCR_MODE", "workflow_only"),
    ];
    let old = server_with(&service).await;
    let admin = old.superuser("ann").await;
    let ui = "/api/ui_settings/";
    let inactive = json!({"configured":false, "mode":"workflow_only"});
    let active = json!({"configured":true, "mode":"workflow_only"});
    assert_eq!(admin.get(ui).await.ok()["settings"]["remote_ocr"], inactive);
    let report = admin.get(ONE).await.ok()[IN_USE].clone();
    assert_eq!(
        report["remote_ocr_engine"]["inactive_reason"],
        "approval_required"
    );
    assert_eq!(report["remote_ocr_mode"]["source"], "environment");
    assert_eq!(report["remote_ocr_mode"]["value"], "workflow_only");
    assert!(report["remote_ocr_api_key"]["value"].is_null());
    assert!(!report.to_string().contains(&key));

    let mut local = service.to_vec();
    local.push((
        "DEPAPER_REMOTE_OCR_APPROVAL",
        "workflow_only https://ocr.example.org/base/",
    ));
    let server = server_with(&local).await;
    let admin = server.superuser("ann").await;
    assert_eq!(admin.get(ui).await.ok()["settings"]["remote_ocr"], active);
    let edited = change(&admin, json!({"remote_ocr_mode":"always"})).await;
    assert_eq!(edited[IN_USE]["remote_ocr_mode"]["source"], "configuration");
    assert_eq!(
        edited[IN_USE]["remote_ocr_engine"]["inactive_reason"],
        "approval_required"
    );
    assert_eq!(
        admin.get(ui).await.ok()["settings"]["remote_ocr"]["configured"],
        false
    );
    let edit =
        json!({"remote_ocr_mode":null, "remote_ocr_endpoint":"https://ocr.example.org/changed"});
    change(&admin, edit).await;
    assert_eq!(admin.get(ui).await.ok()["settings"]["remote_ocr"], inactive);
    let replacement = random_password();
    let restored = change(
        &admin,
        json!({"remote_ocr_endpoint":null, "remote_ocr_api_key":replacement}),
    )
    .await;
    assert!(
        restored[IN_USE]["remote_ocr_engine"]
            .get("inactive_reason")
            .is_none()
    );
    assert!(!restored.to_string().contains(&replacement));
    assert_eq!(admin.get(ui).await.ok()["settings"]["remote_ocr"], active);
}

#[tokio::test]
async fn remote_ocr_does_not_activate_a_key_for_a_different_origin_after_a_restart() {
    let mut server = server_with(&[
        ("PAPERLESS_REMOTE_OCR_ENGINE", "azureai"),
        (
            "PAPERLESS_REMOTE_OCR_ENDPOINT",
            "https://first.example.org/",
        ),
        (
            "DEPAPER_REMOTE_OCR_APPROVAL",
            "always https://second.example.org/",
        ),
    ])
    .await;
    let admin = server.superuser("ann").await;
    change(&admin, json!({"remote_ocr_api_key":random_password()})).await;
    server.change_imports(|settings| {
        settings.remote_ocr = common::config(
            &random_password(),
            &[
                ("PAPERLESS_REMOTE_OCR_ENGINE", "azureai"),
                (
                    "PAPERLESS_REMOTE_OCR_ENDPOINT",
                    "https://second.example.org/",
                ),
                (
                    "DEPAPER_REMOTE_OCR_APPROVAL",
                    "always https://second.example.org/",
                ),
            ],
        )
        .remote_ocr;
    });
    let admin = server.superuser("tom").await;
    let config = admin.get(ONE).await.ok().clone();
    assert_eq!(
        config[IN_USE]["remote_ocr_engine"]["inactive_reason"],
        "key_required"
    );
    let ui = "/api/ui_settings/";
    assert_eq!(
        admin.get(ui).await.ok()["settings"]["remote_ocr"]["configured"],
        false
    );
    change(&admin, json!({"remote_ocr_api_key":random_password()})).await;
    assert_eq!(
        admin.get(ui).await.ok()["settings"]["remote_ocr"]["configured"],
        true
    );
}

#[tokio::test]
async fn remote_ocr_keeps_the_key_with_the_configured_service() {
    let server = server_with(&[]).await;
    let admin = server.superuser("ann").await;
    let first = "https://first.example.org/read";
    let second = "https://second.example.org/read";
    let key = random_password();
    let input = json!({"remote_ocr_endpoint":first,"remote_ocr_api_key":key});
    let answer = change(&admin, input).await;
    assert_eq!(answer["remote_ocr_api_key"], MASK);
    assert!(!answer.to_string().contains(&key));
    for next in [
        second,
        "http://first.example.org/read",
        "https://first.example.org:8443/read",
    ] {
        for value in [
            json!({"remote_ocr_endpoint":next}),
            json!({"remote_ocr_endpoint":next,"remote_ocr_api_key":MASK}),
        ] {
            let refused = admin.send("PATCH", ONE, value).await;
            refused.wrong(&["remote_ocr_api_key"]);
            assert!(!refused.text.contains(&key));
            assert_eq!(admin.get(ONE).await.ok()["remote_ocr_endpoint"], first);
        }
    }
    let replacement = json!({"remote_ocr_endpoint":second,"remote_ocr_api_key":random_password()});
    let after = change(&admin, replacement).await;
    assert_eq!(after["remote_ocr_endpoint"], second);
    assert_eq!(after["remote_ocr_api_key"], MASK);
    let empty = json!({"remote_ocr_api_key":null});
    assert_eq!(
        change(&admin, empty).await["remote_ocr_api_key"],
        Value::Null
    );
}

#[tokio::test]
async fn remote_ocr_an_empty_address_from_a_takeover_uses_the_environment() {
    let first = "https://first.example.org";
    let server = server_with(&[("PAPERLESS_REMOTE_OCR_ENDPOINT", first)]).await;
    server
        .test
        .sql(
            r#"INSERT INTO depaper_configuration (name, value)
                        VALUES ('remote_ocr_endpoint', '""')"#,
        )
        .await;
    let admin = server.superuser("ann").await;
    change(&admin, json!({"remote_ocr_api_key":random_password()})).await;
    let moved =
        json!({"remote_ocr_endpoint":"https://other.example.org","remote_ocr_api_key":MASK});
    admin
        .send("PATCH", ONE, moved)
        .await
        .wrong(&["remote_ocr_api_key"]);
    let same = json!({"remote_ocr_endpoint":first,"remote_ocr_api_key":MASK});
    assert_eq!(change(&admin, same).await["remote_ocr_endpoint"], first);
}

#[tokio::test]
async fn remote_ocr_keeps_the_origin_of_a_saved_key_across_a_restart() {
    let first = "https://first.example.org";
    let second = "https://second.example.org";
    for clear in [false, true] {
        let mut server = server_with(&[("PAPERLESS_REMOTE_OCR_ENDPOINT", first)]).await;
        let admin = server.superuser("ann").await;
        let mut form = json!({"remote_ocr_api_key":random_password()});
        if clear {
            form["remote_ocr_endpoint"] = first.into();
        }
        change(&admin, form).await;
        if clear {
            change(&admin, json!({"remote_ocr_endpoint":null})).await;
        }
        assert_eq!(
            admin.get(ONE).await.ok()["remote_ocr_endpoint"],
            Value::Null
        );

        server.change_imports(|settings| {
            settings.remote_ocr.endpoint = Some(second.parse().unwrap())
        });
        let admin = server.superuser("max").await;
        let moved = json!({"remote_ocr_endpoint":second,"remote_ocr_api_key":MASK});
        admin
            .send("PATCH", ONE, moved)
            .await
            .wrong(&["remote_ocr_api_key"]);
        let restored = json!({"remote_ocr_endpoint":first,"remote_ocr_api_key":MASK});
        assert_eq!(change(&admin, restored).await["remote_ocr_endpoint"], first);
    }
}

#[tokio::test]
async fn remote_ocr_requires_a_key_for_a_different_host_even_before_the_first_key() {
    let server = server_with(&[]).await;
    let admin = server.superuser("ann").await;
    change(
        &admin,
        json!({"remote_ocr_endpoint":"https://first.example.org"}),
    )
    .await;
    change(
        &admin,
        json!({"remote_ocr_endpoint":"https://first.example.org:443/base"}),
    )
    .await;
    for mut body in [
        json!({}),
        json!({"remote_ocr_api_key":null}),
        json!({"remote_ocr_api_key":MASK}),
    ] {
        body["remote_ocr_endpoint"] = "https://next.example.org".into();
        admin
            .send("PATCH", ONE, body)
            .await
            .wrong(&["remote_ocr_api_key"]);
    }
}

#[tokio::test]
async fn remote_ocr_cannot_send_the_environment_key_to_a_saved_endpoint() {
    let first = "https://first.example.org";
    let second = "https://second.example.org";
    let key = random_password();
    let server = server_with(&[
        ("PAPERLESS_REMOTE_OCR_ENDPOINT", first),
        ("PAPERLESS_REMOTE_OCR_API_KEY", &key),
    ])
    .await;
    let admin = server.superuser("ann").await;
    let refused = admin
        .send(
            "PATCH",
            ONE,
            json!({"remote_ocr_endpoint":second, "app_title":"other"}),
        )
        .await;
    refused.wrong(&["remote_ocr_api_key"]);
    assert!(!refused.text.contains(&key));
    let before = admin.get(ONE).await;
    assert_eq!(before.ok()["app_title"], Value::Null);
    assert!(!before.text.contains(&key));
    change(
        &admin,
        json!({"remote_ocr_endpoint":second,"remote_ocr_api_key":random_password()}),
    )
    .await;
    let clear = json!({"remote_ocr_api_key":null});
    admin
        .send("PATCH", ONE, clear)
        .await
        .wrong(&["remote_ocr_api_key"]);
    let both = json!({"remote_ocr_api_key":null,"remote_ocr_endpoint":null});
    assert_eq!(
        change(&admin, both).await["remote_ocr_api_key"],
        Value::Null
    );
}

#[tokio::test]
async fn the_model_addresses_follow_the_network_setting_together() {
    let allow = "PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS";
    let server = server_with(&[(allow, "false")]).await;
    let admin = server.superuser("ann").await;
    let local = "http://127.0.0.1:11434";
    let private = "http://[::1]:11434";
    let both = json!({"app_title":"other", "llm_endpoint":local, "llm_embedding_endpoint":private});
    let before = admin.get(ONE).await;
    admin
        .send("PATCH", ONE, both.clone())
        .await
        .wrong(&["llm_embedding_endpoint", "llm_endpoint"]);
    assert_eq!(before.ok(), admin.get(ONE).await.ok());
    for name in ["llm_endpoint", "llm_embedding_endpoint"] {
        for url in [
            "http://localhost:11434",
            "http://10.0.0.5",
            "http://100.64.0.1",
            "http://[64:ff9b::808:808]",
            "ftp://files.example.org",
        ] {
            admin
                .send("PATCH", ONE, json!({(name):url}))
                .await
                .wrong(&[name]);
        }
        // Only addresses are saved. These checks do not contact a service.
        let public = "https://8.8.8.8/v1";
        assert_eq!(change(&admin, json!({(name):public})).await[name], public);
    }
    for variables in [vec![], vec![(allow, "true")]] {
        let mut other = server_with(&variables).await;
        let admin = other.superuser("ann").await;
        let saved = change(&admin, both.clone()).await;
        assert_eq!(saved["llm_endpoint"], local);
        assert_eq!(saved["llm_embedding_endpoint"], private);

        other.change_imports(|settings| settings.allows_internal_model_servers = false);
        let admin = other.superuser("max").await;
        let edit = json!({"app_title":"Letters", "llm_endpoint":local});
        assert_eq!(change(&admin, edit).await["app_title"], "Letters");
        let clear = json!({"llm_endpoint":null, "llm_embedding_endpoint":""});
        let cleared = change(&admin, clear).await;
        assert_eq!(cleared["llm_endpoint"], Value::Null);
        assert_eq!(cleared["llm_embedding_endpoint"], Value::Null);
    }
}

#[tokio::test]
async fn remote_ocr_can_forget_a_key_without_a_usable_destination() {
    let local = "http://127.0.0.1:9000";
    let allow = "PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS";
    let mut server =
        server_with(&[("PAPERLESS_REMOTE_OCR_ENDPOINT", local), (allow, "false")]).await;
    let admin = server.superuser("ann").await;
    let save =
        json!({"remote_ocr_endpoint":"https://8.8.8.8", "remote_ocr_api_key":random_password()});
    change(&admin, save).await;
    let both = json!({"remote_ocr_endpoint":null, "remote_ocr_api_key":null});
    let cleared = change(&admin, both).await;
    assert_eq!(cleared["remote_ocr_endpoint"], Value::Null);
    assert_eq!(cleared["remote_ocr_api_key"], Value::Null);

    server.change_imports(|settings| settings.remote_ocr.allow_internal = true);
    let admin = server.superuser("max").await;
    change(
        &admin,
        json!({"remote_ocr_endpoint":local, "remote_ocr_api_key":random_password()}),
    )
    .await;
    server.change_imports(|settings| settings.remote_ocr.allow_internal = false);
    let admin = server.superuser("ben").await;
    let cleared = change(&admin, json!({"remote_ocr_api_key":null})).await;
    assert_eq!(cleared["remote_ocr_api_key"], Value::Null);
    assert_eq!(cleared["remote_ocr_endpoint"], local);
    let again = json!({"remote_ocr_api_key":random_password()});
    admin
        .send("PATCH", ONE, again)
        .await
        .wrong(&["remote_ocr_endpoint"]);
    // A client can echo the unchanged address in a full settings form.
    // Saving a different path at that same address must still fail.
    let unchanged = json!({"remote_ocr_api_key":null,"remote_ocr_endpoint":local});
    assert_eq!(change(&admin, unchanged).await, cleared);
    let explicit = json!({"remote_ocr_api_key":null,"remote_ocr_endpoint":format!("{local}/new")});
    admin
        .send("PATCH", ONE, explicit)
        .await
        .wrong(&["remote_ocr_endpoint"]);
}

#[tokio::test]
async fn remote_ocr_respects_the_administrators_network_setting() {
    let allow = "PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS";
    let server = server_with(&[(allow, "false")]).await;
    let admin = server.superuser("ann").await;
    for endpoint in [
        "http://127.0.0.1:9000",
        "http://[::1]:9000",
        "ftp://files.example.org",
    ] {
        let body = json!({"remote_ocr_endpoint":endpoint});
        admin
            .send("PATCH", ONE, body)
            .await
            .wrong(&["remote_ocr_endpoint"]);
    }
    let other = server_with(&[(allow, "true")]).await;
    let admin = other.superuser("max").await;
    let local = "http://127.0.0.1:9000";
    for bad in [
        "https://service.example.org/?other=1",
        "https://user:pass@service.example.org",
        "https://service.example.org/#path",
    ] {
        admin
            .send("PATCH", ONE, json!({"remote_ocr_endpoint":bad}))
            .await
            .wrong(&["remote_ocr_endpoint"]);
    }
    let saved = change(&admin, json!({"remote_ocr_endpoint":local})).await;
    assert_eq!(saved["remote_ocr_endpoint"], local);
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
    assert_eq!(configuration.len(), 48);
    let own = configuration.iter().filter(|(name, _)| *name != IN_USE);
    for (name, value) in own {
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
async fn each_setting_says_which_value_counts() {
    let title = [("PAPERLESS_APP_TITLE", "Letters"), ("PAPERLESS_LLM", "x")];
    let server = server_with(&title).await;
    let anna = server.superuser("anna").await;
    let in_use = async || anna.get(ONE).await.ok()[IN_USE].clone();
    let before = in_use().await;
    assert_eq!(before.as_object().unwrap().len(), 45);
    let of_title = |source: &str, value: Value| {
        json!({
            "variable": "PAPERLESS_APP_TITLE", "has_effect": true, "source": source,
            "value": value,
        })
    };
    assert_eq!(
        before["app_title"],
        of_title("environment", json!("Letters"))
    );
    assert_eq!(before["language"]["value"], "eng");
    assert_eq!(before["language"]["source"], "default");
    // The source is visible even for secrets. The key itself stays private.
    assert_eq!(before["ai_enabled"]["value"], false);
    assert_eq!(before["llm_context_size"]["value"], 8192);
    assert_eq!(before["llm_request_timeout"]["value"], 120);
    let changes = json!({ "app_title": "Bills", "llm_api_key": "s3cret", "barcode_dpi": 300 });
    let changes = change(&anna, changes).await;
    let saved = &changes[IN_USE];
    assert_eq!(
        saved["app_title"],
        of_title("configuration", json!("Bills"))
    );
    assert_eq!(
        saved["llm_api_key"],
        json!({
            "variable": "PAPERLESS_AI_LLM_API_KEY", "has_effect": true, "source": "configuration", "value": null,
        })
    );
    let updated = change(
        &anna,
        json!({"llm_backend":"ollama","llm_context_size":512}),
    )
    .await;
    let model = &updated[IN_USE];
    assert_eq!(model["llm_endpoint"]["value"], "http://localhost:11434");
    assert_eq!(model["llm_model"]["value"], "llama3.1");
    assert_eq!(model["llm_context_size"]["value"], 512);
    assert_eq!(model["llm_context_size"]["source"], "configuration");
    assert_eq!(model["llm_embedding_endpoint"]["has_effect"], true);
    let updated = change(
        &anna,
        json!({
            "llm_embedding_backend":"ollama", "llm_embedding_chunk_size":256
        }),
    )
    .await;
    let embeddings = &updated[IN_USE];
    assert_eq!(
        embeddings["llm_embedding_endpoint"]["value"],
        "http://localhost:11434"
    );
    assert_eq!(embeddings["llm_embedding_model"]["value"], "embeddinggemma");
    assert_eq!(embeddings["llm_embedding_chunk_size"]["value"], 256);
    assert_eq!(embeddings["llm_embedding_api_key"]["value"], Value::Null);
    assert_eq!(
        embeddings["llm_embedding_api_key"]["source"],
        "configuration"
    );
    assert_eq!(
        saved["barcode_dpi"],
        json!({
            "variable": "PAPERLESS_CONSUMER_BARCODE_DPI", "has_effect": true, "source": "configuration", "value": 300,
        })
    );
    // The options can have the password of a service.
    change(
        &anna,
        json!({ "user_args": r#"{"deskew": false, "author": "s3cret"}"# }),
    )
    .await;
    let options = in_use().await;
    assert_eq!(options["user_args"]["source"], "configuration");
    assert_eq!(options["user_args"]["value"], Value::Null);
    assert_eq!(options["deskew"]["source"], "user_args");
    assert_eq!(options["deskew"]["value"], false);
    assert!(!options.to_string().contains("s3cret"), "{options}");
}

#[tokio::test]
async fn ignored_environment_values_leave_the_defaults_in_effect() {
    let server = server_with(&[
        ("PAPERLESS_OCR_LANGUAGE", " "),
        ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "-1"),
        ("PAPERLESS_OCR_USER_ARGS", "[]"),
    ])
    .await;
    let anna = server.superuser("anna").await;
    let answer = anna.get(ONE).await;
    let found = &answer.ok()[IN_USE];
    for (name, value) in [
        ("language", json!("eng")),
        ("max_image_pixels", json!(100_000_000)),
        ("user_args", Value::Null),
    ] {
        assert_eq!(found[name]["source"], "default", "{name}");
        assert_eq!(found[name]["value"], value, "{name}");
        let variables = answer.ok()["externally_configured_variables"]
            .as_array()
            .unwrap();
        assert!(variables.contains(&found[name]["variable"]));
    }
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
        expected[IN_USE]["pages"]["value"] = json!(3);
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
    let mut names: Vec<_> = left
        .filter(|(_, value)| !value.is_null())
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["externally_configured_variables", "id", IN_USE]);
    assert_eq!(list.ok()[0][IN_USE]["app_title"]["source"], "default");
    assert_eq!(list.ok()[0][IN_USE]["pages"]["value"], Value::Null);
}

#[tokio::test]
async fn a_barcode_mapping_must_keep_the_priority_of_its_rules() {
    let server = server_with(&[]).await;
    let anna = server.superuser("anna").await;
    let mapping = r#"{"TAG:urgent":"Rush",".*":"Other"}"#;
    let saved = anna
        .send("PATCH", ONE, json!({"barcode_tag_mapping":mapping}))
        .await;
    assert_eq!(saved.ok()["barcode_tag_mapping"], mapping);
    // A nested object would be sorted with the catch-all rule first.
    let answer = anna
        .request("PATCH", ONE)
        .content(
            "application/json",
            &format!(r#"{{"barcode_tag_mapping":{mapping}}}"#),
        )
        .send()
        .await;
    assert_eq!(answer.status, 400, "{}", answer.json["barcode_tag_mapping"]);
    assert!(answer.json.get("barcode_tag_mapping").is_some());
    assert_eq!(anna.get(ONE).await.ok()["barcode_tag_mapping"], mapping);
}

#[tokio::test]
async fn ocr_options_need_text_and_unsupported_names_leave_the_old_value_alone() {
    let server = server_with(&[]).await;
    let admin = server.superuser("anna").await;
    let reader = server
        .user("reader", &["view_applicationconfiguration"])
        .await;
    let prior = r#"{"output_type": "pdfa-3"}"#;
    change(&admin, json!({"user_args": prior})).await;
    reader
        .send("PATCH", ONE, json!({"user_args": "{}"}))
        .await
        .refused(403);
    for (value, word) in [
        (json!({"optimize": 1}), ""),
        (json!("5"), ""),
        (json!("[1]"), ""),
        (json!("abc"), ""),
        (
            json!(r#"{"input_file_or_options":true}"#),
            "input_file_or_options",
        ),
        (json!(r#"{"sidecar":"unused.txt"}"#), "sidecar"),
        (
            json!(r#"{"deskew":"maybe","output_file":"unused.pdf"}"#),
            "output_file",
        ),
        (
            json!(r#"{"deskew":"maybe","unknown_switch":1}"#),
            "unknown_switch",
        ),
        (
            json!(r#"{"unpaper_args":"--black-threshold 0.3"}"#),
            "--black-threshold",
        ),
        (
            json!(r#"{"unpaper_args":["--black-threshold",0.3]}"#),
            "--black-threshold",
        ),
    ] {
        let answer = admin.send("PATCH", ONE, json!({"user_args":value})).await;
        answer.wrong(&["user_args"]);
        assert!(answer.text.contains(word), "{}", answer.text);
        assert_eq!(admin.get(ONE).await.ok()["user_args"], prior);
    }
}

#[tokio::test]
async fn ocr_options_keep_good_values_beside_a_bad_one() {
    let server = server_with(&[]).await;
    let admin = server.superuser("anna").await;
    let options =
        r#"{"deskew":"maybe","title":"A","output_type":"pdfa-3","max_image_mpixels":0.01}"#;
    let response = change(
        &admin,
        json!({"deskew":false,"output_type":"pdf","user_args":options}),
    )
    .await;
    assert_eq!(response["user_args"], options);
    let after = admin.get(ONE).await;
    let now = &after.ok()[IN_USE];
    assert_eq!(now["deskew"]["value"], false);
    assert_eq!(now["deskew"]["source"], "configuration");
    assert_eq!(now["output_type"]["value"], "pdfa-3");
    assert_eq!(now["output_type"]["source"], "user_args");
    assert_eq!(now["max_image_pixels"]["value"].as_f64(), Some(10_000.0));
    let changed = change(&admin, json!({"max_image_pixels":100_000_000})).await;
    assert_eq!(
        changed[IN_USE]["max_image_pixels"]["value"].as_f64(),
        Some(100_000_000.0)
    );
    for empty in [json!(""), Value::Null] {
        change(&admin, json!({"user_args":options})).await;
        let cleared = change(&admin, json!({"user_args":empty})).await;
        assert_eq!(cleared["user_args"], Value::Null);
        assert_eq!(cleared[IN_USE]["output_type"]["value"], "pdf");
    }
}

#[tokio::test]
async fn ocr_options_cannot_start_a_disabled_engine() {
    let server = server_with(&[]).await;
    let admin = server.superuser("anna").await;
    let options = r#"{"force_ocr":true,"output_type":"pdfa-3","deskew":"yes"}"#;
    let disabled = change(
        &admin,
        json!({"mode":"off","deskew":false,"output_type":"pdf","user_args":options}),
    )
    .await;
    let now = &disabled[IN_USE];
    assert_eq!(now["mode"]["value"], "off");
    for name in ["mode", "output_type", "deskew"] {
        assert_eq!(now[name]["source"], "configuration", "{name}");
    }
    assert_eq!(now["output_type"]["value"], "pdf");
    assert_eq!(now["deskew"]["value"], false);
    let enabled = change(&admin, json!({"mode":"auto"})).await;
    assert_eq!(enabled[IN_USE]["mode"]["value"], "force");
    assert_eq!(enabled[IN_USE]["output_type"]["value"], "pdfa-3");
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
