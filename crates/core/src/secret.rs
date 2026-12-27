//! Secrets that the server needs in clear text again, such as the password of a
//! mail account. The database has them only in a sealed form.
//! `docs/decisions/stored-secrets.md` has the reasons.

use std::fmt;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::{hkdf, hmac};
use serde_json::{Value, json};

use crate::Error;
use crate::random::random_bytes;

/// What a sealed secret begins with. The number is for another form later.
pub(crate) const SEALED: &str = "sealed:1:";

/// What the takeover writes before a secret, because it has no key. So a password
/// that itself begins like a sealed secret is still a password. The crate
/// `depaper-takeover` has the same text.
pub(crate) const CLEAR: &str = "clear:";

/// A secret in clear text. It must not get into a log, a message or an answer.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// What an answer shows in place of a secret.
    pub const MASK: &'static str = "**********";

    pub fn new(text: String) -> Self {
        Self(text)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether a client has sent back what an answer showed. The number of the
    /// signs does not count.
    pub(crate) fn is_mask(&self) -> bool {
        !self.0.is_empty() && self.0.chars().all(|sign| sign == '*')
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

/// Nobody can read a sealed secret: `PAPERLESS_SECRET_KEY` is another one now, or
/// somebody has changed the row by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unreadable;

/// Where a secret belongs, and what it may be used for. Somebody who can write to
/// the database, but does not have the key, cannot move it to another place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place(String);

impl Place {
    /// `use_for` has everything that the secret counts for, always in the same
    /// order.
    pub fn new(table: &str, id: i64, column: &str, use_for: &[Value]) -> Self {
        Self(json!([table, id, column, use_for]).to_string())
    }
}

/// Seals secrets with a key that comes from `PAPERLESS_SECRET_KEY`.
#[derive(Clone)]
pub(crate) struct Seal(Arc<LessSafeKey>);

impl fmt::Debug for Seal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Seal")
    }
}

impl Seal {
    /// The same key signs the sessions, so this one is derived for its own use.
    pub fn new(key: &str) -> Self {
        let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, b"Depaper");
        let key = salt.extract(key.as_bytes());
        let key = key
            .expand(&[b"stored secrets"], &AES_256_GCM)
            .expect("the key has less than 8160 bytes");
        Self(Arc::new(LessSafeKey::new(UnboundKey::from(key))))
    }

    /// The text for the database.
    pub fn close(&self, secret: &Secret, place: &Place) -> Result<String, Error> {
        let nonce = random_bytes::<NONCE_LEN>()?;
        let mut content = secret.0.clone().into_bytes();
        let additional = Aad::from(place.0.as_bytes());
        let nonce_of_ring = Nonce::assume_unique_for_key(nonce);
        self.0
            .seal_in_place_append_tag(nonce_of_ring, additional, &mut content)
            .expect("a secret has less than 64 GB");
        let sealed = [&nonce[..], &content].concat();
        Ok(format!("{SEALED}{}", BASE64_STANDARD.encode(sealed)))
    }

    /// Reads what the database has.
    pub fn open(&self, stored: &str, place: &Place) -> Result<Secret, Unreadable> {
        let Some(sealed) = stored.strip_prefix(SEALED) else {
            return Ok(in_clear(stored));
        };
        let mut sealed = BASE64_STANDARD.decode(sealed).map_err(|_| Unreadable)?;
        let (nonce, content) = sealed.split_at_mut_checked(NONCE_LEN).ok_or(Unreadable)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Unreadable)?;
        let additional = Aad::from(place.0.as_bytes());
        let opened = self.0.open_in_place(nonce, additional, content);
        let text = String::from_utf8(opened.map_err(|_| Unreadable)?.to_vec());
        Ok(Secret(text.map_err(|_| Unreadable)?))
    }
}

/// The key for the signature of the file with the model of the automatic matching. It is
/// derived for this use only, like the one for stored secrets.
pub(crate) fn key_of_model(key: &str) -> hmac::Key {
    let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, b"Depaper");
    let key = salt.extract(key.as_bytes());
    let key = key
        .expand(&[b"model of the automatic matching"], hmac::HMAC_SHA256)
        .expect("the key has less than 8160 bytes");
    hmac::Key::from(key)
}

pub(crate) fn is_sealed(stored: &str) -> bool {
    stored.starts_with(SEALED)
}

/// Whether it is a sealed secret or one from a takeover. Another text was never one.
pub(crate) fn is_marked(stored: &str) -> bool {
    is_sealed(stored) || stored.starts_with(CLEAR)
}

/// The first names of a list for a line of the log.
pub(crate) fn some_of(names: &[String]) -> String {
    const NAMED: usize = 10;
    let named = names[..names.len().min(NAMED)].join(", ");
    match names.len() > NAMED {
        true => format!("{named}, and others"),
        false => named,
    }
}

/// A secret that nobody has sealed yet.
fn in_clear(stored: &str) -> Secret {
    Secret(stored.strip_prefix(CLEAR).unwrap_or(stored).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::random_word;

    fn place(id: i64, server: &str) -> Place {
        Place::new("accounts", id, "password", &[server.into(), 993.into()])
    }

    #[test]
    fn a_secret_opens_only_at_its_place_and_with_its_key() {
        let seal = Seal::new(&random_word(32).unwrap());
        for text in [
            "",
            "pässword 🔑",
            "sealed:1:AAAA",
            "clear:x",
            &"x".repeat(5000),
        ] {
            let secret = Secret::new(text.into());
            let here = place(1, "mail.example.org");
            let sealed = seal.close(&secret, &here).unwrap();
            assert!(is_sealed(&sealed) && (text.is_empty() || !sealed[9..].contains(text)));
            assert_ne!(sealed, seal.close(&secret, &here).unwrap());
            assert_eq!(seal.open(&sealed, &here), Ok(secret));
            assert_eq!(
                seal.open(&sealed, &place(2, "mail.example.org")),
                Err(Unreadable)
            );
            assert_eq!(
                seal.open(&sealed, &place(1, "new.example.org")),
                Err(Unreadable)
            );
            let other = Seal::new(&random_word(32).unwrap());
            assert_eq!(other.open(&sealed, &here), Err(Unreadable));
        }
    }

    #[test]
    fn a_damaged_secret_is_unreadable() {
        let seal = Seal::new(&random_word(32).unwrap());
        let here = place(1, "mail.example.org");
        let sealed = seal.close(&Secret::new("x".into()), &here).unwrap();
        for damaged in [
            SEALED.to_owned(),
            format!("{SEALED}?"),
            format!("{SEALED}AAAA"),
            sealed[..sealed.len() - 4].to_owned(),
            sealed.replacen(SEALED, "sealed:1:AAAA", 1),
        ] {
            assert_eq!(seal.open(&damaged, &here), Err(Unreadable), "{damaged}");
        }
    }

    #[test]
    fn a_secret_in_clear_text_can_begin_like_a_sealed_one() {
        let seal = Seal::new(&random_word(32).unwrap());
        let here = place(1, "mail.example.org");
        for (stored, text) in [
            ("clear:secret", "secret"),
            ("clear:sealed:1:AAAA", "sealed:1:AAAA"),
            ("clear:clear:x", "clear:x"),
            // From a takeover by an older version.
            ("secret", "secret"),
        ] {
            assert!(!is_sealed(stored));
            assert_eq!(seal.open(stored, &here), Ok(Secret::new(text.into())));
        }
    }

    #[test]
    fn nothing_shows_a_secret() {
        let secret = Secret::new("very secret".into());
        assert_eq!(
            format!("{secret:?} {:?}", Some(&secret)),
            "[hidden] Some([hidden])"
        );
        for (text, is_mask) in [
            ("*", true),
            (Secret::MASK, true),
            ("", false),
            ("**x", false),
        ] {
            assert_eq!(Secret::new(text.into()).is_mask(), is_mask);
        }
    }

    #[test]
    fn a_place_has_one_text() {
        // Two different places must not have the same text.
        let one = Place::new("a", 1, "b", &[json!("c\",\"d"), json!(1)]);
        let other = Place::new("a", 1, "b", &[json!("c"), json!("d"), json!(1)]);
        assert_ne!(one, other);
        assert_ne!(
            place(1, "a"),
            Place::new("accounts", 1, "password", &["a".into(), Value::Null])
        );
    }
}
