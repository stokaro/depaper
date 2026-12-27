//! The files of a mail, for the import of mails.

use std::io;
use std::path::Path;

use jiff::tz::TimeZone;
use mail_parser::{Address, HeaderName, MessagePart, PartFlags, PartKind};

use super::letter::{date, is_technical, one_line, open, raw, with_readable_header};
use crate::{Envelope, MailFile, Result};

/// Gives each file with its number to `take`, one after the other. The files of a
/// mail inside of this mail stay in it, because it is a file itself.
pub fn take_apart(
    file: &Path,
    zone: &TimeZone,
    take: impl FnMut(usize, &[u8]) -> io::Result<()>,
) -> Result<Envelope> {
    parts_of(&std::fs::read(file)?, zone, take)
}

pub fn read_header(lines: &[u8], zone: &TimeZone) -> Envelope {
    parts_of(&[lines, b"\r\n\r\n"].concat(), zone, |_, _| Ok(())).unwrap_or_default()
}

fn parts_of(
    content: &[u8],
    zone: &TimeZone,
    mut take: impl FnMut(usize, &[u8]) -> io::Result<()>,
) -> Result<Envelope> {
    let readable = with_readable_header(content);
    let message = open(&readable)?;
    let headers = message.headers();
    let sent = headers.get(HeaderName::Date);
    let sent = sent.and_then(|header| date(&raw(&header)));
    let mut envelope = Envelope {
        subject: one_line(message.subject().unwrap_or_default()),
        message_id: one_line(message.message_id().unwrap_or_default()),
        sent_at: sent.and_then(|sent| sent.microseconds(zone)),
        ..Envelope::default()
    };
    let sender = headers.all_from().flat_map(|list| {
        let first = list.iter().find_map(|entry| match entry {
            Address::Mailbox(mailbox) => Some(mailbox),
            Address::Group(group) => group.mailboxes().next(),
        });
        first.map(|mailbox| {
            let text = |text: Option<_>| text.map(|text: &str| one_line(text));
            (text(mailbox.name()), text(mailbox.address()))
        })
    });
    if let Some((name, address)) = sender.into_iter().next() {
        envelope.sender_name = name.unwrap_or_default();
        envelope.sender_address = address.unwrap_or_default();
    }
    let limits = PartFlags::HEADER_LIMIT | PartFlags::LIMIT_REACHED | PartFlags::NESTING_LIMIT;
    envelope.is_cut = message.parts().any(|part| part.flags().intersects(limits));
    let root = message.root_part();
    envelope.lacks_end = match root.kind() {
        PartKind::Multipart => root.flags().contains(PartFlags::UNTERMINATED),
        _ => true,
    };
    for part in message.root().parts() {
        let Some(file) = file(&part, envelope.files.len()) else {
            continue;
        };
        match part.kind() {
            PartKind::Message(_) => take(envelope.files.len(), part.raw_body())?,
            _ => take(envelope.files.len(), &part.decoded())?,
        }
        envelope.files.push(file);
    }
    Ok(envelope)
}

/// What a person sees as a file. The text of the mail and the parts for mail
/// programs, for example signatures, are none.
fn file(part: &MessagePart<'_>, count: usize) -> Option<MailFile> {
    if matches!(part.kind(), PartKind::Multipart) {
        return None;
    }
    let is_attached = part
        .content_disposition()
        .is_some_and(|value| value.is_attachment());
    let name = one_line(part.attachment_name().unwrap_or_default());
    let is_mail = matches!(part.kind(), PartKind::Message(_));
    let is_text = matches!(part.kind(), PartKind::Text | PartKind::Html);
    if name.is_empty() && !is_attached && !is_mail && (is_text || is_technical(part)) {
        return None;
    }
    // A signature has a name too, and no person wants it as a document.
    if is_technical(part) && !is_attached {
        return None;
    }
    let name = match (name.is_empty(), is_mail) {
        (false, _) => name,
        (true, true) => format!("mail {}.eml", count + 1),
        (true, false) => format!("attachment {}", count + 1),
    };
    Some(MailFile { name, is_attached })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(mail: &str) -> (Envelope, Vec<String>) {
        let mut files = Vec::new();
        let mail = mail.replace('\n', "\r\n");
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        let envelope = parts_of(mail.as_bytes(), &zone, |number, content| {
            assert_eq!(number, files.len());
            files.push(String::from_utf8_lossy(content).into_owned());
            Ok(())
        });
        (envelope.unwrap(), files)
    }

    #[test]
    fn each_file_has_its_name_and_its_place() {
        let (envelope, files) = read(
            "From: \"Blue Harbor Bank\" <bank@example.org>, b@example.org
Subject: =?utf-8?q?M=C3=A4rz?=
Message-ID: <a@example.org>
Date: Fri, 01 Mar 2024 09:00:00 +0000
MIME-Version: 1.0
Content-Type: multipart/mixed; boundary=m

--m
Content-Type: multipart/alternative; boundary=n

--n
Content-Type: text/plain

Hello
--n
Content-Type: text/html

<p>Hello
--n--
--m
Content-Type: application/pdf; name=a.pdf
Content-Disposition: ATTACHMENT; filename=\"../b.pdf\"
Content-Transfer-Encoding: base64

YWJj
--m
Content-Type: image/png; name=logo.png
Content-ID: <logo>

png
--m
Content-Type: text/plain
Content-Disposition: attachment

notes
--m
Content-Type: application/pkcs7-signature; name=smime.p7s

sig
--m
Content-Type: message/rfc822

From: c@example.org
Subject: Inside
Content-Type: application/pdf; name=inside.pdf
Content-Disposition: attachment

inside
--m--
",
        );
        assert_eq!(envelope.subject, "März");
        assert_eq!(envelope.message_id, "a@example.org");
        assert_eq!(envelope.sender_name, "Blue Harbor Bank");
        assert_eq!(envelope.sender_address, "bank@example.org");
        assert_eq!(envelope.sent_at, Some(1_709_283_600_000_000));
        let names: Vec<_> = envelope
            .files
            .iter()
            .map(|file| (&*file.name, file.is_attached))
            .collect();
        assert_eq!(
            names,
            [
                ("../b.pdf", true),
                ("logo.png", false),
                ("attachment 3", true),
                ("mail 4.eml", false),
            ]
        );
        assert_eq!(files[0], "abc");
        assert!(files[3].starts_with("From: c@example.org") && files[3].contains("inside"));
    }

    /// Behind a limit, nobody finds the files.
    #[test]
    fn a_mail_with_too_many_or_too_long_lines_is_cut() {
        let mail = |lines: &str, name: &str| {
            format!(
                "From: a@example.org\n{lines}Content-Type: multipart/mixed; boundary=m\n\n\
                 --m\nContent-Disposition: attachment; filename=\"{name}\"\n\nfile\n--m--\n"
            )
        };
        for (mail, is_cut) in [
            (mail("", "a.pdf"), false),
            (mail(&"X-Line: x\n".repeat(100_000), "a.pdf"), true),
            (mail("", &"a".repeat(2 << 20)), true),
        ] {
            assert_eq!(read(&mail).0.is_cut, is_cut);
        }
    }

    #[test]
    fn only_a_mail_with_parts_shows_that_it_has_its_end() {
        let whole = "From: a@example.org\nContent-Type: multipart/mixed; boundary=m\n\n\
                     --m\n\nText\n--m\nContent-Type: multipart/mixed; boundary=n\n\n\
                     --n\n\nInside\n--n--\n--m--\n";
        for (length, lacks_end) in [
            (whole.len(), false),
            // Behind the last line, nothing matters.
            (whole.len() - 1, false),
            (whole.len() - 3, true),
            (whole.len() - 7, true),
            (100, true),
        ] {
            assert_eq!(read(&whole[..length]).0.lacks_end, lacks_end, "{length}");
        }
        // Without parts, there is no such line. A scanner can send a file as the mail.
        for kind in ["text/plain", "application/pdf; name=a.pdf"] {
            let mail = format!("From: a@example.org\nContent-Type: {kind}\n\nHello\n");
            assert!(read(&mail).0.lacks_end, "{kind}");
        }
    }

    #[test]
    fn a_mail_can_lack_everything() {
        let (envelope, files) = read("From:\nDate: yesterday\n\nHello\n");
        let nothing = Envelope {
            lacks_end: true,
            ..Envelope::default()
        };
        assert_eq!(envelope, nothing);
        assert!(files.is_empty());
        // The time of a server at +01:00.
        let (envelope, _) = read("From: a@example.org\nDate: Fri, 1 Mar 2024 10:00:00\n\nHello\n");
        assert_eq!(envelope.sent_at, Some(1_709_283_600_000_000));
        // The whole mail is a file.
        let (envelope, files) = read(
            "From: a@example.org\nContent-Type: application/pdf; name=a.pdf\n\
             Content-Disposition: attachment\n\npdf\n",
        );
        assert_eq!(envelope.files[0].name, "a.pdf");
        assert_eq!(files[0].trim_end(), "pdf");
    }
}
