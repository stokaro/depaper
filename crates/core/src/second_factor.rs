//! The codes of an authenticator app (RFC 6238): six digits, a new one every 30
//! seconds. And the recovery codes for a user without the app.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use ring::hmac;
use serde_json::{Value, json};

use crate::account_log::{self, Did};
use crate::random::{hexadecimal, random_bytes};
use crate::session::lock_own_account;
use crate::{Actor, Archive, Error, Problems, now};

const STEP_SECONDS: i64 = 30;

/// The steps around the current one whose code is accepted, because the clock
/// of a phone is not exact and typing takes time.
const TOLERANCE: i64 = 1;

const APP: &str = "totp";
const RECOVERY_CODES: &str = "recovery_codes";

/// How many recovery codes a user gets.
const RECOVERY_COUNT: usize = 10;

/// The secrets that a user can turn on, in bytes. Ten are the least that apps
/// use, and more than 64 do not make the hash stronger.
const SECRET: std::ops::RangeInclusive<usize> = 10..=64;

#[derive(FromRow)]
struct Stored {
    secret: String,
}

impl Archive {
    /// A new secret for an authenticator app, in base 32. It has no effect until
    /// the user turns it on.
    pub fn new_app_secret(&self) -> Result<String, Error> {
        Ok(to_base32(&random_bytes::<20>()?))
    }

    /// From now on, the user needs a code after the password. The result is the
    /// recovery codes, or nothing if the code is not the one of this secret.
    /// Nobody can read the codes again later.
    pub async fn turn_on_second_factor(
        &self,
        actor: &Actor,
        secret: &str,
        code: &str,
    ) -> Result<Option<Vec<String>>, Error> {
        let mut transaction = self.database().begin().await?;
        // Two requests at the same moment take turns.
        let (user, _) = lock_own_account(&mut transaction, actor).await?;
        if is_required(&mut transaction, user).await? {
            return Err(Problems::one(Problems::WHOLE, Text::SecondFactorIsOn).into());
        }
        let key = from_base32(secret).filter(|key| SECRET.contains(&key.len()));
        let Some(key) = key else {
            return Err(Problems::one("secret", Text::WrongAppSecret).into());
        };
        let Some(step) = step_of(&key, &without_spaces(code), current_step()) else {
            return Ok(None);
        };
        remove(&mut transaction, user).await?;
        let seed = hexadecimal(&random_bytes::<40>()?);
        let app = json!({ "secret": to_base32(&key) });
        let recovery = json!({ "seed": seed, "used_mask": 0 });
        let columns = ["user_id", "kind", "secret", "last_used_step", "created_at"];
        let insert = Query::insert()
            .into_table(Alias::new("depaper_second_factors"))
            .columns(columns.map(Alias::new))
            // This code was used now.
            .values_panic([
                user.into(),
                APP.into(),
                app.to_string().into(),
                Some(step).into(),
                now().into(),
            ])
            .values_panic([
                user.into(),
                RECOVERY_CODES.into(),
                recovery.to_string().into(),
                None::<i64>.into(),
                now().into(),
            ])
            .take();
        transaction.execute(&insert).await?;
        transaction.commit().await?;
        Ok(Some(recovery_codes(&seed).into()))
    }

    /// Turns the second factor of the own account off, with its recovery codes.
    pub async fn turn_off_second_factor(&self, actor: &Actor) -> Result<(), Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        self.turn_off(actor, user).await
    }

    /// Helps a user who has lost the phone. Whoever can do this needs only the
    /// password of the account, so the right to change users is not enough.
    pub async fn turn_off_second_factor_of(&self, actor: &Actor, user: i64) -> Result<(), Error> {
        if !actor.is_superuser() {
            return Err(Error::Forbidden(Text::SecondFactorProtected));
        }
        self.turn_off(actor, user).await
    }

    async fn turn_off(&self, actor: &Actor, user: i64) -> Result<(), Error> {
        let mut transaction = self.database().begin().await?;
        if actor.user_id() == Some(user) {
            lock_own_account(&mut transaction, actor).await?;
        }
        // An administrator can turn off somebody else's second factor. Lock
        // that account too so a concurrent edit cannot redirect its notice.
        let name = Query::select()
            .columns(["username", "email"].map(Alias::new))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .lock(LockType::Update)
            .take();
        let name: Option<(String, String)> = transaction.fetch_optional(&name).await?;
        let had_app = is_required(&mut transaction, user).await?;
        remove(&mut transaction, user).await?;
        transaction.commit().await?;
        let (name, email) = name.filter(|_| had_app).ok_or(Error::NotFound)?;
        account_log::tell(actor, &name, Did::TurnOffSecondFactor);
        crate::AccountChange::SecondFactorOff.record(user, &email);
        Ok(())
    }
}

async fn remove(connection: &mut Connection, user: i64) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new("depaper_second_factors"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    connection.execute(&delete).await?;
    Ok(())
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
        .and_where(Expr::col(Alias::new("kind")).eq(APP))
        .take();
    Ok(connection.fetch_optional(&statement).await?)
}

/// Accepts a recovery code once. The connection must have a transaction: two
/// requests at the same moment take turns.
pub(crate) async fn use_recovery_code(
    connection: &mut Connection,
    user: i64,
    code: &str,
) -> Result<bool, Error> {
    let of_user = || {
        Expr::col(Alias::new("user_id"))
            .eq(user)
            .and(Expr::col(Alias::new("kind")).eq(RECOVERY_CODES))
    };
    let stored = Query::select()
        .column(Alias::new("secret"))
        .from(Alias::new("depaper_second_factors"))
        .and_where(of_user())
        .lock(LockType::Update)
        .take();
    let Some(Stored { secret }) = connection.fetch_optional(&stored).await? else {
        return Ok(false);
    };
    let mut secret = serde_json::from_str::<Value>(&secret).unwrap_or_default();
    let (Some(seed), Some(used)) = (secret["seed"].as_str(), secret["used_mask"].as_u64()) else {
        tracing::error!("the recovery codes of user {user} are not readable");
        return Ok(false);
    };
    let codes = recovery_codes(seed);
    let code = without_spaces(code);
    // Every code is compared, so that the time tells nothing.
    let found = codes
        .iter()
        .enumerate()
        .fold(None, |found, (number, known)| {
            match is_equal(known, &code) && used & (1 << number) == 0 {
                true => Some(number),
                false => found,
            }
        });
    let Some(number) = found else {
        return Ok(false);
    };
    // The value can have more keys than the two that we know.
    secret["used_mask"] = (used | 1 << number).into();
    let update = Query::update()
        .table(Alias::new("depaper_second_factors"))
        .value(Alias::new("secret"), secret.to_string())
        .value(Alias::new("last_used_at"), now())
        .and_where(of_user())
        .take();
    Ok(connection.execute(&update).await? == 1)
}

/// The codes are not stored, they follow from the seed. The form is that of
/// django-allauth, because the codes on paper must work after the takeover: a
/// code has eight digits from the start of an HMAC with SHA-1 over the numbers
/// of all codes up to this one. The numbers have three places and a comma.
fn recovery_codes(seed: &str) -> [String; RECOVERY_COUNT] {
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, seed.as_bytes());
    let mut numbers = hmac::Context::with_key(&key);
    std::array::from_fn(|number| {
        numbers.update(format!("{number:3},").as_bytes());
        let tag = numbers.clone().sign();
        let start = [0, 1, 2, 3].map(|index| tag.as_ref()[index]);
        format!("{:08}", u32::from_be_bytes(start) % 100_000_000)
    })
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
    let key = serde_json::from_str::<Value>(&stored.secret)
        .ok()
        .and_then(|secret| from_base32(secret["secret"].as_str()?));
    let Some(key) = key else {
        tracing::error!("the authenticator app of user {user} has a secret that is not readable");
        return Ok(false);
    };
    let Some(step) = step_of(&key, &without_spaces(code), current_step()) else {
        return Ok(false);
    };
    let last = || Expr::col(Alias::new("last_used_step"));
    let update = Query::update()
        .table(Alias::new("depaper_second_factors"))
        .value(Alias::new("last_used_step"), step)
        .value(Alias::new("last_used_at"), now())
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .and_where(Expr::col(Alias::new("kind")).eq(APP))
        .and_where(last().is_null().or(last().lt(step)))
        .take();
    // Two requests with one code at the same moment change the row once.
    Ok(connection.execute(&update).await? == 1)
}

/// Many apps show a space in the middle of a code, and people type it.
fn without_spaces(code: &str) -> String {
    code.split_whitespace().collect()
}

fn current_step() -> i64 {
    now() / 1_000_000 / STEP_SECONDS
}

/// The step around the current one that this code belongs to.
fn step_of(key: &[u8], code: &str, current: i64) -> Option<i64> {
    (current - TOLERANCE..=current + TOLERANCE)
        // Every step is compared, so that the time tells nothing.
        .fold(None, |found, step| {
            match is_equal(&code_of(key, step), code) {
                true => Some(step),
                false => found,
            }
        })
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

fn to_base32(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut text = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let (mut buffer, mut bits) = (0_usize, 0);
    for byte in bytes {
        buffer = (buffer << 8 | usize::from(*byte)) & 0xfff;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(LETTERS[buffer >> bits & 31].into());
        }
    }
    if bits > 0 {
        text.push(LETTERS[buffer << (5 - bits) & 31].into());
    }
    text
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

    /// The longer a code is valid, the easier it is to guess.
    #[test]
    fn a_code_counts_only_one_step_before_and_after() {
        let key = random_bytes::<20>().unwrap();
        let current = 50_000_000;
        for step in current - 9..=current + 9 {
            let found = step_of(&key, &code_of(&key, step), current);
            let is_near = (-1..=1).contains(&(step - current));
            assert_eq!(found, is_near.then_some(step), "{}", step - current);
        }
    }

    /// The values come from django-allauth 65.23.3, for a seed of 80 digits as it
    /// makes them. The codes of an installation of paperless-ngx v3.6.3 were
    /// compared with this form too.
    #[test]
    fn the_recovery_codes_are_the_ones_on_the_paper() {
        let digits: Vec<char> = ('0'..='9').chain('a'..='f').collect();
        let seed: String = digits.iter().cycle().take(80).collect();
        let expected = [
            "64942586", "03959085", "07990366", "16418492", "08962862", "26762693", "03257366",
            "85808163", "85026242", "60612046",
        ];
        assert_eq!(recovery_codes(&seed), expected);
    }

    /// The values of RFC 4648, section 10.
    #[test]
    fn a_secret_is_base_32() {
        assert_eq!(from_base32("MZXW6YTBOI======").unwrap(), b"foobar");
        assert_eq!(from_base32("mzxw6").unwrap(), b"foo");
        assert_eq!(to_base32(b"foobar"), "MZXW6YTBOI");
        let bytes: Vec<u8> = (0..=255).collect();
        for length in 1..bytes.len() {
            let text = to_base32(&bytes[..length]);
            assert_eq!(from_base32(&text).unwrap(), bytes[..length], "{length}");
        }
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
