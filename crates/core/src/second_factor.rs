//! The codes of an authenticator app (RFC 6238): six digits, a new one every 30
//! seconds.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow};
use ring::hmac;

use crate::{Error, now};

const STEP_SECONDS: i64 = 30;

/// The steps around the current one whose code is accepted, because the clock
/// of a phone is not exact and typing takes time.
const TOLERANCE: i64 = 1;

#[derive(FromRow)]
struct Stored {
    secret: String,
}

/// Whether the user has to give a code after the password.
pub(crate) async fn is_required(connection: &mut Connection, user: i64) -> Result<bool, Error> {
    Ok(stored(connection, user).await?.is_some())
}

async fn stored(connection: &mut Connection, user: i64) -> Result<Option<Stored>, Error> {
    let statement = Query::select()
        .column(Alias::new("secret"))
        .from(Alias::new("depaper_second_factors"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .and_where(Expr::col(Alias::new("kind")).eq("totp"))
        .take();
    Ok(connection.fetch_optional(&statement).await?)
}

/// Accepts a code once. After it, no code of the same or an earlier moment is
/// accepted.
pub(crate) async fn use_code(
    connection: &mut Connection,
    user: i64,
    code: &str,
) -> Result<bool, Error> {
    let Some(stored) = stored(connection, user).await? else {
        return Ok(false);
    };
    let key = serde_json::from_str::<serde_json::Value>(&stored.secret)
        .ok()
        .and_then(|secret| from_base32(secret["secret"].as_str()?));
    let Some(key) = key else {
        tracing::error!("the authenticator app of user {user} has a secret that is not readable");
        return Ok(false);
    };
    let current = now() / 1_000_000 / STEP_SECONDS;
    let step = (current - TOLERANCE..=current + TOLERANCE)
        // Every step is compared, so that the time tells nothing.
        .fold(None, |found, step| {
            match is_equal(&code_of(&key, step), code) {
                true => Some(step),
                false => found,
            }
        });
    let Some(step) = step else {
        return Ok(false);
    };
    let last = || Expr::col(Alias::new("last_used_step"));
    let update = Query::update()
        .table(Alias::new("depaper_second_factors"))
        .value(Alias::new("last_used_step"), step)
        .value(Alias::new("last_used_at"), now())
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .and_where(Expr::col(Alias::new("kind")).eq("totp"))
        .and_where(last().is_null().or(last().lt(step)))
        .take();
    // Two requests with one code at the same moment change the row once.
    Ok(connection.execute(&update).await? == 1)
}

fn code_of(key: &[u8], step: i64) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, key);
    let tag = hmac::sign(&key, &step.to_be_bytes());
    let bytes = tag.as_ref();
    let offset = usize::from(bytes[bytes.len() - 1] & 15);
    let number = [0, 1, 2, 3].map(|index| bytes[offset + index]);
    let number = u32::from_be_bytes(number) & 0x7fff_ffff;
    format!("{:06}", number % 1_000_000)
}

fn is_equal(expected: &str, given: &str) -> bool {
    let differences = expected
        .bytes()
        .zip(given.bytes())
        .fold(0, |differences, (one, other)| differences | (one ^ other));
    expected.len() == given.len() && differences == 0
}

fn from_base32(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 5 / 8);
    let (mut buffer, mut bits) = (0_u32, 0);
    for character in text.trim_end_matches('=').chars() {
        let value = match character.to_ascii_uppercase() {
            letter @ 'A'..='Z' => letter as u32 - 'A' as u32,
            digit @ '2'..='7' => digit as u32 - '2' as u32 + 26,
            _ => return None,
        };
        buffer = (buffer << 5 | value) & 0xfff;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    (!bytes.is_empty()).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of RFC 6238, appendix B, with six digits.
    #[test]
    fn the_codes_are_the_ones_of_the_standard() {
        let key: Vec<u8> = (b'1'..=b'9').chain(*b"0").cycle().take(20).collect();
        for (seconds, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_234_567_890, "005924"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code_of(&key, seconds / STEP_SECONDS), code);
        }
    }

    /// The values of RFC 4648, section 10.
    #[test]
    fn a_secret_is_base_32() {
        assert_eq!(from_base32("MZXW6YTBOI======").unwrap(), b"foobar");
        assert_eq!(from_base32("mzxw6").unwrap(), b"foo");
        assert_eq!(from_base32("MZ1"), None);
        assert_eq!(from_base32(""), None);
    }

    #[test]
    fn only_the_same_code_is_equal() {
        assert!(is_equal("123456", "123456"));
        for other in ["123457", "12345", "1234567", ""] {
            assert!(!is_equal("123456", other));
        }
    }
}
