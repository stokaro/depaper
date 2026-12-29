//! How the server delivers the built interface. `web/README.md` has the duties.

mod common;

use std::path::Path;

use common::browser::{Browser, LOGIN, web_folder};
use common::{Answer, Server, TestDatabase};
use depaper_database::System;
use depaper_http::WebFiles;
use serde_json::json;

const FILE: &str = "/assets/index-a1.js";

struct Installation {
    server: Server,
    /// The end of this value deletes the files.
    folder: tempfile::TempDir,
}

async fn installation(variables: &[(&str, &str)]) -> Installation {
    let folder = tempfile::tempdir().unwrap();
    let web = folder.path().join("web");
    std::fs::create_dir(&web).unwrap();
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::with_settings(database, variables, |settings| {
        settings.web = Some(web_folder(&web));
    });
    Installation {
        server: server.await,
        folder,
    }
}

async fn server(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

async fn signed_in(server: &Server) -> Browser<'_> {
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(server);
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    answer.leads_to();
    browser
}

/// The nonce in the policy, which must be the one in the page.
fn nonce(page: &Answer) -> String {
    let policy = page.header("content-security-policy");
    let (_, nonce) = policy.split_once("'nonce-").unwrap();
    let (nonce, _) = nonce.split_once('\'').unwrap();
    let meta = format!(r#"<meta property="csp-nonce" content="{nonce}">"#);
    assert!(page.text.contains(&meta), "{}", page.text);
    nonce.into()
}

#[tokio::test]
async fn a_page_is_for_users_who_are_signed_in() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[]).await;
    for path in ["/", "/documents", "/no/such/page", "/index.html"] {
        let answer = server.get(path).send().await;
        assert!(answer.leads_to().starts_with("/accounts/login/?next=/"));
        assert_eq!(answer.header("x-version"), "");
    }
    let browser = signed_in(&server).await;
    let page = browser.get("/documents").await;
    assert_eq!(page.status, 200);
    assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
    assert_eq!(page.header("cache-control"), "private, no-store");
    assert_eq!(page.header("x-version"), "3.6.3");
    assert!(page.text.contains(r#"<base href="/">"#));
    let policy = page.header("content-security-policy");
    for part in [
        "default-src 'none'",
        "script-src 'self'",
        // No blob: the interface prints without a frame.
        "frame-src 'self';",
        "frame-ancestors 'self'",
        "manifest-src 'self';",
    ] {
        assert!(policy.contains(part), "{policy}");
    }
    assert!(!policy.contains("unsafe-inline"), "{policy}");

    let nonces = [nonce(&page), nonce(&browser.get("/documents").await)];
    assert_ne!(nonces[0], nonces[1]);
    assert!(nonces[0].len() >= 32);

    let answer = browser.request("POST", "/dashboard").send().await;
    assert_eq!(answer.status, 405);
    assert_eq!(answer.header("allow"), "GET, HEAD, OPTIONS");
}

/// A browser can lose the cookie, and the interface needs it for each change.
#[tokio::test]
async fn a_page_gives_a_csrf_token() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[]).await;
    let browser = signed_in(&server).await;
    let token = browser.cookie("csrftoken").unwrap();
    browser.get("/").await;
    assert_eq!(browser.cookie("csrftoken").unwrap(), token);
    browser.set_cookie("csrftoken", "short");
    browser.get("/").await;
    assert!(browser.cookie("csrftoken").unwrap().len() >= 32);
}

#[tokio::test]
async fn files_are_for_everybody() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[]).await;
    let long = "public, max-age=31536000, immutable";
    let short = "public, max-age=3600";
    for (path, content_type, caching) in [
        (FILE, "text/javascript; charset=utf-8", long),
        ("/assets/pdf/6/openjpeg.wasm", "application/wasm", long),
        ("/assets/pdf/6/LICENSE", "application/octet-stream", long),
        ("/assets/texts/6/de/start.json", "application/json", long),
        ("/licenses/font.txt", "text/plain; charset=utf-8", short),
        ("/icon.svg", "image/svg+xml", short),
        ("/icons/192.png", "image/png", short),
        (
            "/static/assets/index-a1.js",
            "text/javascript; charset=utf-8",
            long,
        ),
    ] {
        let answer = server.get(path).send().await;
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.header("content-type"), content_type);
        assert_eq!(answer.header("cache-control"), caching);
        assert!(answer.cookies().is_empty());
    }
}

#[tokio::test]
async fn compression_of_lists_follows_the_request_and_the_administrators_setting() {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use std::io::Read;
    for (enabled, variables) in [
        (true, &[][..]),
        (false, &[("PAPERLESS_ENABLE_COMPRESSION", "false")][..]),
    ] {
        let Installation {
            server,
            folder: _folder,
        } = installation(variables).await;
        let user = server.superuser("anne").await;
        let path = "/api/tags/";
        for id in 0..8 {
            user.create(
                path,
                json!({"name": format!("North building invoice {id}")}),
            )
            .await;
        }
        let plain = user.get(path).await;
        assert_eq!(plain.ok()["count"], 8);
        assert!(plain.content.len() > 1024);
        assert_eq!(plain.header("content-encoding"), "");
        let browser = Browser::new(&server);
        browser
            .sign_in(LOGIN, "anne", &user.password)
            .await
            .leads_to();
        let session = browser.cookie("sessionid").unwrap();
        for (site, compressed) in [("cross-site", false), ("same-origin", enabled)] {
            let request = Request::builder()
                .uri(path)
                .header("host", "depaper.test")
                .header("cookie", format!("sessionid={session}"))
                .header("authorization", "Other irrelevant")
                .header("sec-fetch-site", site)
                .header("accept-encoding", "gzip")
                .body(Body::empty())
                .unwrap();
            let response = server.raw(request).await;
            assert_eq!(response.status(), 200);
            assert_eq!(
                response.headers().contains_key("content-encoding"),
                compressed,
                "{site}"
            );
        }
        for (accept, compressed) in [
            ("gzip", enabled),
            ("*;q=1, gzip;q=0", false),
            ("gzip;Q=0, *", false),
            ("br", false),
        ] {
            let request = Request::builder()
                .uri(path)
                .header("host", "depaper.test")
                .header("authorization", format!("Token {}", user.token))
                .header("accept-encoding", accept)
                .body(Body::empty())
                .unwrap();
            let response = server.raw(request).await;
            assert_eq!(response.status(), 200);
            let headers = response.headers();
            assert_eq!(
                headers.get("content-encoding").map(|v| v.to_str().unwrap()),
                compressed.then_some("gzip")
            );
            if enabled {
                assert!(
                    headers
                        .get_all("vary")
                        .iter()
                        .any(|value| value == "Accept-Encoding")
                );
            }
            let encoded = to_bytes(response.into_body(), 100_000).await.unwrap();
            if compressed {
                assert!(encoded.len() < plain.content.len());
                let mut bytes = vec![];
                flate2::read::MultiGzDecoder::new(&encoded[..])
                    .read_to_end(&mut bytes)
                    .unwrap();
                assert_eq!(bytes, plain.content);
            } else {
                assert_eq!(encoded[..], plain.content);
            }
        }
        let script = server
            .get(FILE)
            .header("accept-encoding", "gzip")
            .send()
            .await;
        assert_eq!(
            script.header("content-encoding"),
            if enabled { "gzip" } else { "" }
        );
    }
}

#[tokio::test]
async fn a_browser_gets_the_small_copy_of_a_file() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[]).await;
    let get = async |path: &str, accepted: &str| {
        let call = server.get(path).header("accept-encoding", accepted);
        call.send().await
    };
    let varies = |answer: &Answer| {
        let mut names = answer.headers.get_all("vary").iter();
        names.any(|name| name == "Accept-Encoding")
    };
    for (path, accepted, encoding, text) in [
        (FILE, "gzip, br", "gzip", "the small copy"),
        ("/static/assets/index-a1.js", "*", "gzip", "the small copy"),
        (FILE, "gzip;q=0", "", "export {}"),
        (FILE, "gzip;Q=0", "", "export {}"),
        (FILE, "", "", "export {}"),
    ] {
        let answer = get(path, accepted).await;
        assert_eq!(answer.status, 200);
        assert_eq!(answer.text, text, "{path} {accepted}");
        assert_eq!(answer.header("content-encoding"), encoding);
        assert_eq!(
            answer.header("content-type"),
            "text/javascript; charset=utf-8"
        );
        assert!(varies(&answer), "{:?}", answer.headers);
    }
    // This one has no copy.
    let answer = get("/licenses/font.txt", "gzip").await;
    assert_eq!(answer.header("content-encoding"), "");
    assert!(!varies(&answer), "{:?}", answer.headers);

    // The size of these answers would tell something about their secrets.
    let browser = signed_in(&server).await;
    for path in ["/documents", LOGIN, "/api/ui_settings/", "/api/users/"] {
        for answer in [
            get(path, "gzip").await,
            browser
                .request("GET", path)
                .header("accept-encoding", "gzip")
                .send()
                .await,
        ] {
            assert_eq!(answer.header("content-encoding"), "", "{path}");
        }
    }
}

/// A browser must not take a page for a missing script, and nothing outside of
/// the folder can be read.
#[tokio::test]
async fn a_missing_file_is_not_a_page() {
    let Installation { server, folder } = installation(&[]).await;
    std::fs::write(folder.path().join("secret.txt"), "secret").unwrap();
    let browser = signed_in(&server).await;
    for path in [
        "/assets/none.js",
        "/assets/",
        "/static/none.js",
        "/assets/../../secret.txt",
        "/assets/%2e%2e/%2e%2e/secret.txt",
        "/assets/..%2f..%2fsecret.txt",
        "/static/../secret.txt",
        "/static//etc/passwd",
    ] {
        let answer = browser.get(path).await;
        assert_eq!(answer.status, 404, "{path}");
        assert!(!answer.text.contains("secret"));
    }
}

#[tokio::test]
async fn the_page_knows_its_place() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
    ])
    .await;
    let browser = signed_in(&server).await;
    for path in ["/documents", "/paperless/documents"] {
        let page = browser.get(path).await;
        assert!(page.text.contains(r#"<base href="/paperless/">"#));
        assert!(
            page.text
                .contains(r#"<meta name="cookie-prefix" content="a_">"#)
        );
        assert!(page.text.contains(r#"src="./assets/index-a1.js""#));
        nonce(&page);
    }
    for path in [FILE.to_owned(), format!("/paperless{FILE}")] {
        assert_eq!(server.get(&path).send().await.status, 200, "{path}");
    }
}

#[tokio::test]
async fn the_files_can_have_another_address() {
    for (address, start) in [
        ("/files/", "/files/"),
        ("/paperless/files", "/paperless/files/"),
        // It would need another server.
        ("https://cdn.example.com/", "./"),
        ("\"><script>", "./"),
    ] {
        let Installation {
            server,
            folder: _folder,
        } = installation(&[
            ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
            ("PAPERLESS_STATIC_URL", address),
        ])
        .await;
        let page = signed_in(&server).await.get("/").await;
        let script = format!(r#"src="{start}assets/index-a1.js""#);
        assert!(page.text.contains(&script), "{address} {}", page.text);
        if let Some(start) = start.strip_suffix('/').filter(|start| *start != ".") {
            let answer = server.get(&format!("{start}{FILE}")).send().await;
            assert_eq!(answer.status, 200, "{address}");
        }
    }
}

/// The logo of the settings, without one that an administrator has saved.
#[tokio::test]
async fn the_logo_is_for_everybody_and_harmless() {
    let mut server = server(&[]).await;
    let media = server.folder.path().join("media");
    let logos = media.join("logo");
    std::fs::create_dir(&logos).unwrap();
    std::fs::write(logos.join("Ä b.svg"), "<svg/>").unwrap();
    std::fs::write(logos.join("a.html"), "<html>").unwrap();
    std::fs::write(media.join("b.png"), "secret").unwrap();
    std::os::unix::fs::symlink(media.join("b.png"), logos.join("link.png")).unwrap();
    for path in ["/logo/", "/logo/a.html"] {
        assert_eq!(server.get(path).send().await.status, 404, "{path}");
    }

    for setting in ["/logo/Ä b.svg", "logo/Ä b.svg"] {
        server.restart(&[("PAPERLESS_APP_LOGO", setting)]);
        // An old page has the name of the last logo.
        for path in ["/logo/", "/logo/old.png", "/logo/a/b", "/logo/..%2Fb.png"] {
            let answer = server.get(path).send().await;
            assert_eq!((answer.status.as_u16(), &*answer.text), (200, "<svg/>"));
            assert_eq!(answer.header("content-type"), "image/svg+xml");
            assert_eq!(answer.header("x-content-type-options"), "nosniff");
            assert_eq!(answer.header("cache-control"), "no-cache");
            let policy = answer.header("content-security-policy");
            assert!(policy.starts_with("default-src 'none'") && policy.ends_with("; sandbox"));
            assert_eq!(
                answer.header("content-disposition"),
                "attachment; filename=\"A b.svg\"; filename*=utf-8''%C3%84%20b.svg"
            );
        }
    }
    let head = server.request("HEAD", "/logo/").send().await;
    assert_eq!((head.status.as_u16(), &*head.text), (200, ""));

    for outside in [
        "../../data/db.sqlite3",
        "/logo/../b.png",
        "logo/link.png",
        "/logo/a.html",
        "/logo/none.png",
        "/logo/",
        "/logo//b.png",
        "b.png",
        "https://example.test/logo/a.png",
    ] {
        server.restart(&[("PAPERLESS_APP_LOGO", outside)]);
        for path in ["/logo/", "/logo/b.png"] {
            let answer = server.get(path).send().await;
            assert_eq!(answer.status, 404, "{outside}: {path}");
        }
    }

    server.restart(&[("PAPERLESS_FORCE_SCRIPT_NAME", "/docs")]);
    let answer = server.get("/docs/logo").send().await;
    assert_eq!(answer.leads_to(), "/docs/logo/");
}

#[tokio::test]
async fn the_icon_is_for_everybody() {
    let answer = server(&[]).await.get("/favicon.ico").send().await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), "image/x-icon");
    assert_eq!(
        answer.header("content-disposition"),
        "inline; filename=\"favicon.ico\""
    );
    // The start of the format, and three pictures.
    assert!(answer.content.starts_with(&[0, 0, 1, 0, 3, 0]));
}

/// A home screen shows it, and nobody has to sign in for it.
#[tokio::test]
async fn the_manifest_has_the_title_and_the_path_of_the_installation() {
    const MANIFEST: &str = "/manifest.webmanifest";
    let manifest = async |server: &Server| server.get(MANIFEST).send().await;
    let plain = server(&[]).await;
    let answer = manifest(&plain).await;
    let icon = |name: &str, sizes: &str, purpose: &str| {
        let src = format!("/icons/{name}.png");
        json!({ "src": src, "sizes": sizes, "type": "image/png", "purpose": purpose })
    };
    // Everybody can read this, so it has no version and nothing about users.
    let expected = json!({
        "name": "Depaper",
        "short_name": "Depaper",
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "background_color": "#dfe5e9",
        "theme_color": "#dfe5e9",
        "icons": [
            icon("192", "192x192", "any"),
            icon("512", "512x512", "any"),
            icon("round-512", "512x512", "maskable"),
        ],
    });
    assert_eq!(answer.ok(), &expected);
    let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public");
    for icon in answer.json["icons"].as_array().unwrap() {
        let name = icon["src"].as_str().unwrap().trim_start_matches('/');
        assert!(public.join(name).is_file(), "{name}");
    }
    assert_eq!(answer.header("content-type"), "application/manifest+json");
    assert_eq!(answer.header("cache-control"), "no-cache");
    assert_eq!(answer.header("x-version"), "");
    assert!(answer.cookies().is_empty());

    let long = "Ä".repeat(1000);
    for title in [
        r#"The "Smith" \ family"#,
        "</script><b>&amp;",
        long.as_str(),
    ] {
        let variables = [
            ("PAPERLESS_APP_TITLE", title),
            ("PAPERLESS_FORCE_SCRIPT_NAME", "/papers"),
        ];
        let answer = manifest(&server(&variables).await).await;
        assert_eq!(answer.ok()["name"], title);
        assert_eq!(answer.json["short_name"], title);
        assert_eq!(answer.json["start_url"], "/papers/");
        assert_eq!(answer.json["scope"], "/papers/");
        assert_eq!(answer.json["icons"][0]["src"], "/papers/icons/192.png");
    }

    // The configuration page wins over the environment.
    let server = server(&[("PAPERLESS_APP_TITLE", "Environment")]).await;
    let admin = server.superuser("admin").await;
    let path = "/api/config/1/";
    let saved = admin.send("PATCH", path, json!({ "app_title": "Our papers" }));
    saved.await.ok();
    assert_eq!(manifest(&server).await.ok()["name"], "Our papers");
}

/// Without this, a dark interface would begin with a white page.
#[tokio::test]
async fn the_page_begins_in_the_mode_of_the_user() {
    let Installation {
        server,
        folder: _folder,
    } = installation(&[]).await;
    let user = server
        .user("anna", &["view_uisettings", "add_uisettings"])
        .await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    let modes = [
        (json!({}), "<html lang=\"en\">", "light dark"),
        (
            json!({ "use_system": false, "enabled": true }),
            "<html lang=\"en\" data-theme=\"dark\">",
            "dark",
        ),
        (
            json!({ "use_system": false, "enabled": false }),
            "<html lang=\"en\" data-theme=\"light\">",
            "light",
        ),
        (
            json!({ "use_system": true }),
            "<html lang=\"en\">",
            "light dark",
        ),
    ];
    for (stored, root, scheme) in modes {
        let settings = json!({ "settings": { "dark_mode": stored } });
        user.send("POST", "/api/ui_settings/", settings).await.ok();
        let page = browser.get("/documents").await;
        assert!(page.text.contains(root), "{}", page.text);
        let scheme = format!(r#"<meta name="color-scheme" content="{scheme}" />"#);
        assert!(page.text.contains(&scheme), "{}", page.text);
        // The bar of a phone has the same mode.
        for (mode, color) in [("light", "#dfe5e9"), ("dark", "#12181c")] {
            let media = match () {
                () if scheme.contains("light dark") => format!("(prefers-color-scheme: {mode})"),
                () if scheme.contains(mode) => "all".into(),
                () => "not all".into(),
            };
            let bar = format!(r#"media="{media}" content="{color}""#);
            assert!(page.text.contains(&bar), "{bar}: {}", page.text);
        }
    }
}

#[tokio::test]
async fn a_server_without_the_files_says_so() {
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::new(database).await;
    let answer = signed_in(&server).await.get("/documents").await;
    assert_eq!(answer.status, 404);
    assert!(answer.text.contains("no files"), "{}", answer.text);
}

#[test]
fn a_folder_with_another_content_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    assert!(WebFiles::open(folder.path()).is_err());
    std::fs::write(folder.path().join("index.html"), "<html>").unwrap();
    let error = WebFiles::open(folder.path()).unwrap_err().to_string();
    assert!(error.contains("index.html"), "{error}");
}

/// A package can put links into the folder. A blank page would not say why.
#[cfg(unix)]
#[test]
fn a_link_in_the_folder_is_refused() {
    use std::os::unix::fs::symlink;

    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("place");
    std::fs::create_dir(&place).unwrap();
    web_folder(&place);
    let web = folder.path().join("web");
    // The folder itself can be a link.
    symlink(&place, &web).unwrap();
    WebFiles::open(&web).unwrap();
    for (target, link) in [("assets", "more"), ("icon.svg", "assets/other.svg")] {
        symlink(place.join(target), place.join(link)).unwrap();
        let error = WebFiles::open(&web).unwrap_err().to_string();
        assert!(
            error.contains("is a link") && error.contains(link),
            "{error}"
        );
        std::fs::remove_file(place.join(link)).unwrap();
    }
}
