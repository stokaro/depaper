//! Optional checks with an administrator-installed copy of GnuPG and PDFium.
//! Every command uses a new private key directory. No real mailbox or key.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{SOON, World, count, letter, one, protected_letter, until};
use serde_json::json;

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        Self(
            tempfile::Builder::new()
                .permissions(std::fs::Permissions::from_mode(0o700))
                .tempdir()
                .unwrap(),
        )
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn call(&self, tool: &str, options: &[&str]) -> Vec<u8> {
        let reply = Command::new(tool)
            .env("GNUPGHOME", self.path())
            .arg("--homedir")
            .arg(self.path())
            .args(options)
            .output()
            .unwrap();
        assert!(reply.status.success(), "{tool} failed: {}", reply.status);
        reply.stdout
    }

    fn seal(&self, content: &[u8]) -> Vec<u8> {
        let recipient = "shop@example.org";
        self.call(
            "gpg",
            &[
                "--no-options",
                "--batch",
                "--pinentry-mode",
                "loopback",
                "--passphrase",
                "",
                "--quick-generate-key",
                recipient,
                "default",
                "default",
                "1d",
            ],
        );
        let input = self.path().join("letter");
        std::fs::write(&input, content).unwrap();
        let data = self.call(
            "gpg",
            &[
                "--no-options",
                "--batch",
                "--armor",
                "--recipient",
                recipient,
                "--encrypt",
                "--output",
                "-",
                input.to_str().unwrap(),
            ],
        );
        protected_letter(std::str::from_utf8(&data).unwrap())
    }

    fn socket(&self) -> PathBuf {
        let path = self.call("gpgconf", &["--list-dirs", "agent-socket"]);
        PathBuf::from(std::str::from_utf8(&path).unwrap().trim())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        // A linked socket belongs to the home that created the agent.
        if self.path().join("private-keys-v1.d").is_dir()
            && !self.path().join("S.gpg-agent").is_symlink()
        {
            let _ = Command::new("gpgconf")
                .arg("--homedir")
                .arg(self.path())
                .args(["--kill", "gpg-agent"])
                .status();
        }
    }
}

fn configure(world: &mut World, home: &Home, enabled: bool) {
    let path = std::env::var_os("DEPAPER_PDFIUM").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/pdfium")
                .join(format!("libpdfium{}", std::env::consts::DLL_SUFFIX))
        },
        PathBuf::from,
    );
    assert!(path.is_file());
    world
        .installation
        .command
        .env("DEPAPER_PDFIUM", path)
        .env("PAPERLESS_OCR_MODE", "off")
        .env("PAPERLESS_ENABLE_GPG_DECRYPTOR", enabled.to_string())
        .env("PAPERLESS_EMAIL_GNUPG_HOME", home.path());
}

fn account(world: &mut World, scope: i32) {
    let server = world.installation.start();
    let client = world.installation.client(&server);
    world.account(&client, "Box", &world.password);
    let id = one(&client, "mail_rules", "Box")["id"].as_i64().unwrap();
    client.change(
        &format!("/api/mail_rules/{id}/"),
        &json!({"consumption_scope":scope,"assign_title_from":1}),
    );
}

const SUBJECT: &str = "March books";

fn with_pdfs(keys: &Home, sample: &[u8], copies: usize) -> Vec<u8> {
    let part = format!(
        "--items\r\nContent-Type: application/pdf\r\nContent-Transfer-Encoding: base64\r\n\
        Content-Disposition: attachment; filename=\"Private-book.pdf\"\r\n\r\n{}\r\n",
        STANDARD.encode(sample)
    );
    let message = format!(
        "Subject: {SUBJECT}\r\nContent-Type: multipart/mixed; boundary=items\r\n\r\n\
        --items\r\nContent-Type: text/plain\r\n\r\nReceipt\r\n{}--items--\r\n",
        part.repeat(copies)
    );
    keys.seal(message.as_bytes())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn a_duplicate_has_a_private_error_and_a_public_log() {
    let keys = Home::new();
    let pdf = depaper_test_documents::create("text-base-fonts.pdf").unwrap();
    let sealed = with_pdfs(&keys, &pdf.content, 2);
    let mut world = World::new("disable").await;
    configure(&mut world, &keys, true);
    world
        .installation
        .command
        .env("PAPERLESS_CONSUMER_DELETE_DUPLICATES", "true");
    account(&mut world, 1);
    world.office.put("INBOX", &sealed);
    let (_, log) = world.run("mail_fetcher");
    assert!(log.contains("2 files"));
    let server = world.installation.start();
    let client = world.installation.client(&server);
    until("the duplicate", SOON, || {
        client.tasks().iter().any(|t| t["status"] == "failure")
    });
    let failed = client
        .tasks()
        .into_iter()
        .find(|t| t["status"] == "failure")
        .unwrap();
    assert!(failed["result_data"]["duplicate_of"].is_number());
    assert!(failed.to_string().contains("Private-book.pdf"));
    assert_eq!(count(&client), 1);
    drop(server);
    check_privacy(&world);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn parts_of_an_encrypted_scan_keep_their_names_private() {
    let keys = Home::new();
    let [stack, ..] = depaper_test_documents::barcodes::samples();
    let sealed = with_pdfs(&keys, &stack.content, 1);
    let mut world = World::new("disable").await;
    configure(&mut world, &keys, true);
    world
        .installation
        .command
        .env("PAPERLESS_CONSUMER_ENABLE_BARCODES", "true");
    account(&mut world, 1);
    world.office.put("INBOX", &sealed);
    let (_, log) = world.run("mail_fetcher");
    assert!(log.contains("1 file"));
    let server = world.installation.start();
    let client = world.installation.client(&server);
    until("all three parts", SOON, || count(&client) == 3);
    assert!(
        client
            .tasks()
            .iter()
            .any(|task| task.to_string().contains("Private-book_document_"))
    );
    drop(server);
    check_privacy(&world);
}

fn check_privacy(world: &World) {
    let logs = world.database.directory.path().join("log");
    for file in ["paperless.log", "mail.log"] {
        let contents = std::fs::read_to_string(logs.join(file)).unwrap();
        assert!(
            !contents.contains(SUBJECT)
                && !contents.contains("book.pdf")
                && !contents.contains("Private-book"),
            "{file}"
        );
    }
    let scratch = world.installation.folder.path().join("scratch");
    assert_eq!(std::fs::read_dir(scratch).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn mailbox_actions_and_recognition_use_the_outer_headers() {
    let keys = Home::new();
    let message = format!(
        "Subject: {SUBJECT}\r\nMessage-ID: <inside@example.org>\r\nContent-Type: text/plain\r\n\r\nReceipt"
    );
    let sealed = keys.seal(message.as_bytes());
    let mut world = World::new("disable").await;
    configure(&mut world, &keys, true);
    account(&mut world, 2);
    world.office.put("INBOX", &sealed);
    let (code, _) = world.run("mail_fetcher");
    assert_eq!(code, Some(0));
    {
        let server = world.installation.start();
        let client = world.installation.client(&server);
        until("the message", SOON, || count(&client) == 1);
    }
    let (_, log) = world.run("mail_fetcher");
    let applied = world.office.letters("INBOX") == [(1, vec!["\\Seen".to_owned()])];
    assert!(!log.contains(SUBJECT));
    world.office.create("INBOX", 44);
    world.office.put("INBOX", &letter("A temporary message"));
    world.office.remove("INBOX", 1);
    assert_eq!(world.office.put("INBOX", &sealed), 2);
    let (_, log) = world.run("mail_fetcher");
    let recognized = log.contains("0 files of 0 mails");
    assert!(
        applied && recognized,
        "marked read = {applied}, recognized after renumbering = {recognized}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn an_unsupported_attachment_does_not_log_its_decrypted_name() {
    let keys = Home::new();
    let name = "Private-March-Invoice.xyz";
    let message = format!(
        "Subject: {SUBJECT}\r\nContent-Type: multipart/mixed; boundary=items\r\n\r\n\
        --items\r\nContent-Type: text/plain\r\n\r\nReceipt\r\n\
        --items\r\nContent-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\n\
        Content-Disposition: attachment; filename=\"{name}\"\r\n\r\nAAECAwQFBgcICQ==\r\n--items--\r\n"
    );
    let sealed = keys.seal(message.as_bytes());
    let mut world = World::new("disable").await;
    configure(&mut world, &keys, true);
    account(&mut world, 1);
    world.office.put("INBOX", &sealed);
    let (_, log) = world.run("mail_fetcher");
    let file =
        std::fs::read_to_string(world.database.directory.path().join("log/mail.log")).unwrap();
    assert!(log.contains("cannot import a file") || file.contains("cannot import a file"));
    assert!(!log.contains(name) && !file.contains(name));
    assert!(!log.contains(SUBJECT) && !file.contains(SUBJECT));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn the_right_key_retries_the_mail_and_keeps_the_pdf() {
    let keys = Home::new();
    let empty = Home::new();
    let sample = depaper_test_documents::create("text-base-fonts.pdf")
        .unwrap()
        .content;
    let message = format!(
        "Subject: {SUBJECT}\r\nContent-Type: multipart/mixed; boundary=items\r\n\r\n\
        --items\r\nContent-Type: text/plain\r\n\r\nReceipt\r\n\
        --items\r\nContent-Type: application/pdf\r\nContent-Transfer-Encoding: base64\r\n\
        Content-Disposition: attachment; filename=\"book.pdf\"\r\n\r\n{}\r\n--items--\r\n",
        STANDARD.encode(&sample)
    );
    let sealed = keys.seal(message.as_bytes());
    let mut off = World::new("disable").await;
    configure(&mut off, &keys, false);
    account(&mut off, 1);
    off.office.put("INBOX", &sealed);
    let (code, log) = off.run("mail_fetcher");
    assert_eq!(code, Some(0));
    assert!(log.contains("0 file") && !log.contains("cannot decrypt") && !log.contains(SUBJECT));
    drop(off);

    let mut world = World::new("disable").await;
    configure(&mut world, &empty, true);
    account(&mut world, 1);
    world.office.put("INBOX", &sealed);
    world.office.put("INBOX", &letter("Other"));
    let (_, log) = world.run("mail_fetcher");
    assert!(log.contains("cannot decrypt") && log.contains("1 file") && !log.contains(SUBJECT));
    configure(&mut world, &keys, true);
    let (code, log) = world.run("mail_fetcher");
    assert_eq!(code, Some(0));
    assert!(log.contains("1 file") && !log.contains(SUBJECT), "{log}");
    let server = world.installation.start();
    let client = world.installation.client(&server);
    until("both messages", SOON, || count(&client) == 2);
    let list = client.json("/api/documents/", &[]);
    let found = list["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["title"] == SUBJECT)
        .unwrap();
    let path = format!("/api/documents/{}/download/?original=true", found["id"]);
    let (status, bytes) = client.get(&path, &[]);
    assert_eq!(status, 200);
    assert!(bytes == sample);
    drop(server);
    check_privacy(&world);
    let log =
        std::fs::read_to_string(world.database.directory.path().join("log/mail.log")).unwrap();
    assert!(
        log.lines()
            .any(|line| line.contains("[ERROR]") && line.contains("cannot decrypt"))
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs local gpg, gpgconf and PDFium"]
async fn a_public_keyring_and_the_agent_socket_are_enough_for_whole_mail() {
    let keys = Home::new();
    let message = format!("Subject: {SUBJECT}\r\nContent-Type: text/plain\r\n\r\nReceipt");
    let sealed = keys.seal(message.as_bytes());
    for name in ["pubring.kbx", "pubring.gpg"] {
        let client_home = Home::new();
        if name == "pubring.kbx" {
            std::fs::copy(keys.path().join(name), client_home.path().join(name)).unwrap();
        } else {
            let public = keys.call("gpg", &["--no-options", "--batch", "--export"]);
            std::fs::write(client_home.path().join(name), public).unwrap();
        }
        let socket = client_home.socket();
        assert!(socket.starts_with(client_home.path()));
        symlink(keys.socket(), &socket).unwrap();
        let mut world = World::new("disable").await;
        configure(&mut world, &client_home, true);
        account(&mut world, 2);
        world.office.put("INBOX", &sealed);
        let (code, log) = world.run("mail_fetcher");
        assert_eq!(code, Some(0));
        assert!(log.contains("1 file") && !log.contains(SUBJECT), "{log}");
        let server = world.installation.start();
        let client = world.installation.client(&server);
        until("the message", SOON, || count(&client) == 1);
        let list = client.json("/api/documents/", &[]);
        let mail = &list["results"][0];
        assert_eq!(mail["title"], SUBJECT);
        let path = format!("/api/documents/{}/download/?original=true", mail["id"]);
        let (status, bytes) = client.get(&path, &[]);
        assert_eq!(status, 200);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("From: Shop <shop@example.org>"));
        assert!(text.ends_with(&message));
        assert!(!text.contains("multipart/encrypted"));
        drop(server);
        check_privacy(&world);
        let private = client_home.path().join("private-keys-v1.d");
        assert!(!private.exists() || std::fs::read_dir(private).unwrap().next().is_none());
    }
}
