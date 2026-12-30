//! The two MIME layers of an encrypted mail. Only the mail importer talks to GnuPG.

use mail_parser::MessageParser;

use crate::error::{FileError, Result};

/// The outer header block and the decoded ciphertext. Other MIME types
/// follow the usual path, including encrypted files in a mixed message.
fn envelope(raw: &[u8]) -> Result<Option<(&[u8], Vec<u8>)>> {
    let Some(mail) = MessageParser::default().parse(raw) else {
        return Ok(None);
    };
    let root = mail.root_part();
    if !root.is_content_type("multipart", "encrypted")
        || !root
            .content_type()
            .and_then(|kind| kind.attribute("protocol"))
            .is_some_and(|name| name.eq_ignore_ascii_case("application/pgp-encrypted"))
    {
        return Ok(None);
    }
    let mut parts = root.children();
    let (Some(control), Some(payload), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(FileError::EncryptedMail.into());
    };
    if root.has_problems()
        || !control.is_content_type("application", "pgp-encrypted")
        || !payload.is_content_type("application", "octet-stream")
    {
        return Err(FileError::EncryptedMail.into());
    }
    let (version, problems) = control.decoded_checked();
    if !problems.is_empty() || !version.trim_ascii().eq_ignore_ascii_case(b"Version: 1") {
        return Err(FileError::EncryptedMail.into());
    }
    let (bytes, problems) = payload.decoded_checked();
    if !problems.is_empty() || bytes.is_empty() {
        return Err(FileError::EncryptedMail.into());
    }
    let header = raw
        .get(root.offset_header() as usize..root.offset_body() as usize)
        .ok_or(FileError::EncryptedMail)?;
    Ok(Some((header, bytes.into_owned())))
}

/// Keep folded lines and the exact body bytes. The old MIME wrapper no
/// longer describes the body, even when the inner part has no encoding.
fn combine(header: &[u8], inner: &[u8], limit: u64) -> Result<Vec<u8>> {
    let parse = MessageParser::default();
    let outside = parse.parse(header).ok_or(FileError::EncryptedMail)?;
    let inside = parse.parse(inner).ok_or(FileError::EncryptedMail)?;
    if inside.headers().is_empty() || inner.len() as u64 > limit {
        return Err(FileError::EncryptedMail.into());
    }
    let mut bytes = Vec::new();
    for field in outside.headers().iter() {
        let name = field.raw_name();
        if name.to_ascii_lowercase().starts_with("content-") || inside.headers().contains(name) {
            continue;
        }
        let line = header
            .get(field.offset_field() as usize..field.offset_end() as usize)
            .ok_or(FileError::EncryptedMail)?;
        if !line.ends_with(b"\n") || (bytes.len() + line.len() + inner.len()) as u64 > limit {
            return Err(FileError::EncryptedMail.into());
        }
        bytes.extend_from_slice(line);
    }
    bytes.extend_from_slice(inner);
    Ok(bytes)
}

pub const HEADER: &str = "outer.header";
pub const CIPHER: &str = "message.pgp";
pub const INNER: &str = "inner.mime";
pub const JOINED: &str = "message.eml";

pub fn split(
    context: &super::context::Context<'_>,
    input: &std::path::Path,
    zone: &jiff::tz::TimeZone,
) -> Result<Option<depaper_office::Envelope>> {
    let source = std::fs::read(input)?;
    let Some((header, bytes)) = envelope(&source)? else {
        return Ok(None);
    };
    std::fs::write(context.file(HEADER), header)?;
    std::fs::write(context.file(CIPHER), bytes)?;
    Ok(Some(depaper_office::read_mail_header(header, zone)))
}

pub fn join(
    context: &super::context::Context<'_>,
    input: &std::path::Path,
    limit: u64,
) -> Result<()> {
    let header = std::fs::read(context.file(HEADER))?;
    let clear = std::fs::read(input)?;
    std::fs::write(context.file(JOINED), combine(&header, &clear, limit)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: &[u8] = b"Subject: Public\r\nFrom: Ada\r\n\t<ada@example.org>\r\n\
        Message-ID: <a@example.org>\r\nContent-Type: multipart/encrypted;\r\n\
        \tprotocol=\"application/pgp-encrypted\"; boundary=m\r\n\r\n\
        --m\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n\
        --m\r\nContent-Type: application/octet-stream\r\n\
        Content-Transfer-Encoding: base64\r\n\r\nY2l0eQ==\r\n--m--\r\n";

    #[test]
    fn only_a_pgp_envelope_yields_the_decoded_second_part() {
        let (header, bytes) = envelope(BOX).unwrap().unwrap();
        assert_eq!(bytes, b"city");
        assert!(header.starts_with(b"Subject: Public"));
        assert!(!header.windows(3).any(|s| s == b"--m"));
        for other in [
            "Content-Type: text/plain\r\n\r\n-----BEGIN PGP MESSAGE-----\r\n".to_owned(),
            String::from_utf8_lossy(BOX).replace("multipart/encrypted", "multipart/mixed"),
            String::from_utf8_lossy(BOX)
                .replace("application/pgp-encrypted", "application/example"),
        ] {
            assert!(envelope(other.as_bytes()).unwrap().is_none());
        }
        for damaged in [
            String::from_utf8_lossy(BOX).replace("Version: 1", "Version: 7"),
            String::from_utf8_lossy(BOX).replace("Y2l0eQ==", "!"),
            String::from_utf8_lossy(BOX).replace(
                "--m--",
                "--m\r\nContent-Type: text/plain\r\n\r\nmore\r\n--m--",
            ),
        ] {
            assert!(envelope(damaged.as_bytes()).is_err());
        }
    }

    #[test]
    fn inner_headers_win_and_the_outer_boundary_never_becomes_part_of_the_mail() {
        let (header, _) = envelope(BOX).unwrap().unwrap();
        let inner = b"subject: Private\r\nContent-Type: text/plain\r\n\r\nMarch";
        let result = combine(header, inner, 1024).unwrap();
        assert_eq!(
            result,
            b"From: Ada\r\n\t<ada@example.org>\r\nMessage-ID: <a@example.org>\r\n\
            subject: Private\r\nContent-Type: text/plain\r\n\r\nMarch"
        );
        assert!(combine(header, inner, result.len() as u64 - 1).is_err());
        assert_eq!(combine(header, inner, result.len() as u64).unwrap(), result);
        assert!(combine(header, b"", 1024).is_err());
    }
}
