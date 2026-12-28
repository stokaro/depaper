//! The logo of the application configuration. The program of the server checks
//! each file as its own child process, so these tests are here. The other
//! settings have theirs in `crates/http/tests/configuration.rs`.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use std::fs;
use std::io::Cursor;

use common::{Answer, Part, Server, TestDatabase, User, text};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};

const ONE: &str = "/api/config/1/";
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 2"><path id="a" fill="#0b5468" d="M0 0h2v2h-2z"/><use href="#a"/></svg>"##;

fn picture(format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(3, 2, Rgb([200, 30, 30]));
    picture.write_to(&mut file, format).unwrap();
    file.into_inner()
}

fn logo<'a>(name: &'a str, content: &'a [u8]) -> Part<'a> {
    Part {
        name: "app_logo",
        file: Some(name),
        content,
    }
}

async fn send(user: &User<'_>, parts: &[Part<'_>]) -> Answer {
    user.request("PATCH", ONE).parts(parts).send().await
}

/// The names in the folder with the logo.
fn files(server: &Server) -> Vec<String> {
    let Ok(folder) = fs::read_dir(server.folder.path().join("media/logo")) else {
        return Vec::new();
    };
    let names = folder.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| name != ".depaper-archive").collect();
    names.sort_unstable();
    names
}

on_every_system! {
    async fn a_new_logo_takes_the_place_of_the_old_one(database: TestDatabase) {
        let server = Server::with(database, &[("PAPERLESS_FORCE_SCRIPT_NAME", "/docs")]).await;
        let anna = server.superuser("anna").await;
        assert_eq!(server.get("/logo/").send().await.status, 404);

        let parts = [logo("../../Äö (1).svg", SVG.as_bytes()), text("app_title", "Our papers")];
        let saved = send(&anna, &parts).await;
        let address = "http://depaper.test/docs/logo/%C3%84%C3%B6_1.png";
        assert_eq!(saved.ok()["app_logo"], address);
        assert_eq!(saved.json["app_title"], "Our papers");
        assert_eq!(files(&server), ["Äö_1.png"]);
        // Without a credential, and also under the name of another logo.
        for path in ["/logo/", "/logo/%C3%84%C3%B6_1.png", "/docs/logo/other.png"] {
            let answer = server.get(path).send().await;
            assert_eq!(answer.status, 200, "{path}");
            assert_eq!(answer.header("content-type"), "image/png");
            assert!(answer.header("content-disposition").starts_with("attachment; "));
            assert!(answer.header("content-security-policy").ends_with("; sandbox"));
        }
        // No browser gets the drawing itself.
        let drawn = fs::read(server.folder.path().join("media/logo/Äö_1.png")).unwrap();
        let drawn = image::load_from_memory(&drawn).unwrap().into_rgba8();
        assert_eq!(drawn.dimensions(), (2000, 1000));
        assert_eq!(drawn.get_pixel(10, 10).0, [0x0b, 0x54, 0x68, 255]);
        assert_eq!(drawn.get_pixel(1990, 990).0, [0; 4]);
        // The pages show both without a restart.
        let page = server.get("/accounts/login/").send().await.text;
        assert!(page.contains(r#"src="/docs/logo/Äö_1.png" alt="Our papers""#), "{page}");
        let settings = anna.get("/api/ui_settings/").await.json["settings"].clone();
        assert_eq!(settings["app_logo"], "/logo/Äö_1.png");
        assert_eq!(settings["app_title"], "Our papers");

        // A client that changes another setting sends the address back.
        let mut object = saved.json.clone();
        object["app_title"] = json!("Papers");
        let changed = anna.send("PUT", ONE, object.clone()).await;
        // The server recomputes the effective title even when the client sends the old one.
        object["settings_in_use"]["app_title"]["value"] = json!("Papers");
        assert_eq!(changed.ok(), &object);
        assert_eq!(files(&server), ["Äö_1.png"]);

        let saved = send(&anna, &[logo("new.png", &picture(ImageFormat::Png))]).await;
        assert_eq!(saved.ok()["app_logo"], "http://depaper.test/docs/logo/new.png");
        assert_eq!(files(&server), ["new.png"]);
        let answer = server.get("/logo/").send().await;
        assert_eq!(answer.header("content-type"), "image/png");
        // The same name again must not lose the file.
        let saved = send(&anna, &[logo("new.png", &picture(ImageFormat::Png))]).await;
        assert!(saved.ok()["app_logo"].as_str().unwrap().contains("/logo/new"));
        assert_eq!(files(&server).len(), 1);
        assert_eq!(server.get("/logo/").send().await.status, 200);

        let removed = anna.send("PATCH", ONE, json!({ "app_logo": null })).await;
        assert_eq!(removed.ok()["app_logo"], Value::Null);
        assert_eq!(server.get("/logo/").send().await.status, 404);
        assert_eq!(files(&server), [""; 0]);
        server.wait_for(0, "depaper_configuration WHERE name LIKE '%logo%'").await;
        send(&anna, &[logo("a.gif", &picture(ImageFormat::Gif))]).await.ok();
        assert_eq!(anna.delete(ONE).await.status, 204);
        assert_eq!(files(&server), [""; 0]);
        server.wait_for(0, "depaper_configuration").await;
    }

    /// paperless-ngx v3.6.3 uses the same folder.
    async fn only_a_file_of_depaper_is_deleted(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.superuser("anna").await;
        send(&anna, &[logo("a.svg", SVG.as_bytes())]).await.ok();
        let folder = server.folder.path().join("media/logo");
        // The other program has put its own file there.
        fs::remove_file(folder.join("a.png")).unwrap();
        fs::write(folder.join("a.png"), "other").unwrap();
        fs::write(folder.join("b.png"), "other").unwrap();
        let saved = send(&anna, &[logo("b.svg", SVG.as_bytes())]).await;
        let name = saved.ok()["app_logo"].as_str().unwrap().rsplit('/').next().unwrap();
        assert!(name.starts_with("b_"), "{name}");
        assert_eq!(files(&server), ["a.png", "b.png", name]);

        // An old installation without a logo can have an empty text there.
        server.test.sql("UPDATE depaper_configuration SET value = '\"\"' WHERE name = 'app_logo'").await;
        assert_eq!(anna.get(ONE).await.json["app_logo"], Value::Null);
        assert_eq!(server.get("/logo/").send().await.status, 404);
        let path = format!("logo/{name}");
        server.test.sql(&format!(
            "UPDATE depaper_configuration SET value = '\"{path}\"' WHERE name = 'app_logo'"
        )).await;

        // This one is from the takeover: nothing says that Depaper stored it.
        server.test.sql("DELETE FROM depaper_configuration WHERE name = 'depaper_logo_file'").await;
        send(&anna, &[logo("c.svg", SVG.as_bytes())]).await.ok();
        assert_eq!(files(&server), ["a.png", "b.png", name, "c.png"]);
        assert_eq!(anna.delete(ONE).await.status, 204);
        assert_eq!(files(&server), ["a.png", "b.png", name]);
        for name in ["a.png", "b.png"] {
            assert_eq!(fs::read(folder.join(name)).unwrap(), b"other");
        }
    }

    /// The last one wins, and no file stays that nobody uses.
    async fn two_logos_at_the_same_moment_leave_one(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.superuser("anna").await;
        let picture = picture(ImageFormat::Png);
        for _ in 0..3 {
            let first = [
                logo("one.svg", SVG.as_bytes()),
                text("app_title", "One"),
            ];
            let second = [logo("other.png", &picture), text("app_title", "Other")];
            let (one, other) = tokio::join!(
                send(&anna, &first),
                send(&anna, &second),
            );
            one.ok();
            other.ok();
            let current = anna.get(ONE).await.json;
            let expected = match current["app_title"].as_str() {
                Some("One") => "one.png",
                _ => "other.png",
            };
            assert_eq!(files(&server), [expected]);
            assert_eq!(current["app_logo"], format!("http://depaper.test/logo/{expected}"));
            assert_eq!(server.get("/logo/").send().await.status, 200);
            assert_eq!(anna.delete(ONE).await.status, 204);
        }
    }
}

#[tokio::test]
async fn a_file_that_is_no_logo_changes_nothing() {
    let server = Server::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let anna = server.superuser("anna").await;
    send(&anna, &[logo("good.svg", SVG.as_bytes())]).await.ok();
    let good = fs::read(server.folder.path().join("media/logo/good.png")).unwrap();
    let script = SVG.replace("<use href=\"#a\"/>", "<script>alert(1)</script>");
    let handler = SVG.replace("<svg ", "<svg onload=\"alert(1)\" ");
    let outside = SVG.replace("#a\"/>", "https://example.test/a.svg#a\"/>");
    let png = picture(ImageFormat::Png);
    let long = format!("{}.png", "a".repeat(100));
    for (name, content) in [
        ("script.svg", script.as_bytes()),
        ("script.png", script.as_bytes()),
        ("handler.svg", handler.as_bytes()),
        ("outside.svg", outside.as_bytes()),
        ("text.txt", b"Only words."),
        ("text.png", b"Only words."),
        ("page.svg", b"<html><body>a</body></html>"),
        ("empty.png", b""),
        ("half.png", &png[..png.len() / 2]),
        (&long, &png),
    ] {
        let parts = [logo(name, content), text("app_title", "New")];
        let answer = send(&anna, &parts).await;
        assert_eq!(answer.status, 400, "{name}: {}", answer.text);
        let fields: Vec<_> = answer.json.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["app_logo"], "{name}: {}", answer.text);
    }
    assert_eq!(files(&server), ["good.png"]);
    assert!(fs::read(server.folder.path().join("media/logo/good.png")).unwrap() == good);
    assert_eq!(anna.get(ONE).await.json["app_title"], Value::Null);

    // Nobody has chosen a file in the form.
    let parts = [logo("", b""), text("app_title", "New")];
    assert_eq!(send(&anna, &parts).await.ok()["app_title"], "New");
    assert_eq!(files(&server), ["good.png"]);
    // A user without the right does not even start the check.
    let bert = server
        .user("bert", &["view_applicationconfiguration"])
        .await;
    let answer = send(&bert, &[logo("bert.svg", SVG.as_bytes())]).await;
    assert_eq!(answer.status, 403);
    assert_eq!(files(&server), ["good.png"]);
}
