//! The mail samples stay the same from run to run. None needs a mail server.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use depaper_test_documents::{create, mail};
use sha2::{Digest, Sha256};

fn part(body: &str, marker: &str) -> Vec<u8> {
    let (_, part) = body.split_once(marker).unwrap();
    let (_, content) = part.split_once("\r\n\r\n").unwrap();
    let content = content.split("\r\n--").next().unwrap();
    STANDARD.decode(content.replace("\r\n", "")).unwrap()
}

#[test]
fn the_reader_can_open_the_picture_and_the_attached_pdf() {
    let messages = mail::samples();
    let order = &messages
        .iter()
        .find(|(name, _)| *name == "order.eml")
        .unwrap()
        .1;
    let order = std::str::from_utf8(order).unwrap();
    for marker in [mail::ONLY_PLAIN, mail::ONLY_HTML, "cid:box@example.test"] {
        assert!(order.contains(marker));
    }
    let picture = part(order, "Content-ID: <box@example.test>");
    assert!(picture.starts_with(b"\x89PNG\r\n\x1a\n"));
    let file = part(
        order,
        "Content-Disposition: attachment; filename=invoice.pdf",
    );
    assert_eq!(file, create("text-base-fonts.pdf").unwrap().content);
}

#[test]
fn the_message_files_are_reproducible() {
    let mut facts = Vec::new();
    for (name, data) in mail::samples() {
        let message = std::str::from_utf8(&data).unwrap();
        assert!(message.ends_with("\r\n"));
        assert!(!message.replace("\r\n", "").contains(['\n', '\r']));
        let (header, body) = message.split_once("\r\n\r\n").unwrap();
        assert!(header.contains("@example.test"));
        match name {
            "plain.eml" => assert!(body.contains("Blue cabinet")),
            "order.eml" => assert!(header.contains("Your order 4711")),
            "broken-date.eml" => {
                assert!(header.contains("Date: not a date"));
                assert!(body.contains("Green cabinet"));
            }
            "sealed.eml" => {
                assert!(header.contains("smime-type=enveloped-data"));
                let envelope = STANDARD.decode(body.replace("\r\n", "")).unwrap();
                assert!(!message.contains("Violet locker"));
                assert!(envelope.starts_with(&[0x30, 0x82]));
                assert!(!message.contains("PRIVATE KEY"));
            }
            _ => panic!("a new message needs its facts"),
        }
        let hash: String = Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        facts.push(format!("{name} {hash}"));
    }
    let expected = [
        "plain.eml 8abc9777afb55290981ba0780c4149d5f67c701091483b08a306b1908cdb5ee0",
        "order.eml 107418101536f2577d26cc4108976b4a03cb674a69556823baef7ccc06697125",
        "broken-date.eml 91ac96e074bd2fa448281baa58bb2730f550d168409bec8e16d2eb9aaaef7dc3",
        "sealed.eml a1712e8a38f3fa0f403a5e128fa4e357749c32573725d629da79f628ab9a3dff",
    ];
    assert_eq!(facts, expected);
}
