//! Passwords: the form in the database, the check, and the rules for new ones.
//!
//! A new password has the usual text form of Argon2id,
//! `$argon2id$v=19$m=<memory>,t=<passes>,p=<lanes>$<salt>$<hash>`. A password from
//! an old installation has the form of the reference,
//! `pbkdf2_sha256$<rounds>$<salt>$<hash>`, until its user signs in.
//! `docs/decisions/passwords.md` has the reasons for the numbers.

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::num::NonZeroU32;

use argon2::password_hash::{self, PasswordHasher, PasswordVerifier, phc::PasswordHash};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_texts::Text;
use ring::pbkdf2;

use crate::Error;
use crate::queue::Queue;
use crate::random::random_bytes;

/// The memory for one check, in KiB. One check needs 0.06 to 0.3 seconds of
/// one processor.
const MEMORY: u32 = 64 * 1024;
const PASSES: u32 = 3;
/// More lanes help only with a thread for each of them.
const LANES: u32 = 1;

/// A stored text can come from a damaged database, or from an export that a
/// stranger made. One that asks for more is not checked, because a single
/// sign-in could stop the server. The limits leave room for larger numbers in
/// later versions.
const MOST_MEMORY: u32 = 4 * MEMORY;
const MOST_PASSES: u32 = 4 * PASSES;

/// How many checks run at the same time. Half of the processors stay for
/// everything else. Together the checks use at most 256 MiB, so that a computer
/// with 1 GB of memory has enough for the rest too.
fn most_checks(processors: usize) -> usize {
    processors.div_ceil(2).min(4)
}

/// Whether somebody can sign in with a password at all. A form that Depaper does not know is
/// as good as no password, see [`Check::Unreadable`].
pub(crate) fn is_usable(stored: &str) -> bool {
    Form::read(stored).is_some()
}

/// The start of a password from an old installation.
pub(crate) const OLD_FORM: &str = "pbkdf2_sha256$";

/// The rounds of the reference in v3.6.3. An old password can have fewer.
const OLD_ROUNDS: NonZeroU32 = NonZeroU32::new(1_000_000).unwrap();

/// The same limit for the old form.
const MOST_OLD_ROUNDS: u32 = 10 * OLD_ROUNDS.get();

/// The bytes of SHA-256. A longer hash would need all rounds again for each 32
/// bytes.
const OLD_LENGTH: usize = 32;

/// Passwords that attackers try first, one in each line, in lowercase and in
/// order. They are the ones of the first 20,000 in the list
/// `xato-net-10-million-passwords` of SecLists that keep the other rules.
static COMMON: &str = include_str!("common-passwords.txt");

const SHORTEST: usize = 8;

/// The text for the column `password_hash`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Hash(String);

impl Hash {
    /// Nobody can sign in with a password then. The form is from the reference.
    pub fn unusable() -> Self {
        Self("!".into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn of(password: &str) -> Result<Self, Error> {
        let numbers = const {
            match Params::new(MEMORY, PASSES, LANES, None) {
                Ok(numbers) => numbers,
                Err(_) => panic!("Argon2 does not allow these numbers"),
            }
        };
        let salt = random_bytes::<16>()?;
        let hash = Argon2::from(numbers).hash_password_with_salt(password.as_bytes(), &salt);
        Ok(Self(hash.map_err(no_memory)?.to_string()))
    }

    /// Whether a new password would have the same form and the same numbers.
    fn is_new_form(stored: &str) -> bool {
        stored.starts_with(&format!("$argon2id$v=19$m={MEMORY},t={PASSES},p={LANES}$"))
    }
}

impl std::fmt::Debug for Hash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("(hidden)")
    }
}

/// The numbers and the salt are always right, so only the memory can be missing.
fn no_memory(error: password_hash::Error) -> Error {
    tracing::error!(
        "a check of a password needs {} MiB of memory: {error}",
        MEMORY / 1024
    );
    Error::Busy
}

/// A stored text that Depaper can check.
enum Form<'a> {
    Argon(Box<PasswordHash>),
    Old(OldHash<'a>),
}

impl<'a> Form<'a> {
    fn read(stored: &'a str) -> Option<Self> {
        if let Some(old) = OldHash::read(stored) {
            return Some(Self::Old(old));
        }
        let hash = PasswordHash::new(stored).ok();
        let hash = hash.filter(|hash| is_argon(hash) && is_complete_and_small(hash));
        hash.map(|hash| Self::Argon(Box::new(hash)))
    }
}

fn is_argon(stored: &PasswordHash) -> bool {
    let is_known = |version| Version::try_from(version).is_ok();
    stored.algorithm.as_str().parse::<Algorithm>().is_ok() && stored.version.is_none_or(is_known)
}

/// Whether the password matches a text of Argon2, or nothing if Depaper cannot
/// check this text.
fn matches(password: &str, stored: &PasswordHash) -> Result<Option<bool>, Error> {
    // The numbers come from the stored text.
    match Argon2::default().verify_password(password.as_bytes(), stored) {
        Ok(()) => Ok(Some(true)),
        Err(password_hash::Error::PasswordInvalid) => Ok(Some(false)),
        Err(error @ password_hash::Error::OutOfMemory) => Err(no_memory(error)),
        Err(_) => Ok(None),
    }
}

/// Whether the text has all of its parts, and its check needs a sensible amount
/// of memory and time.
fn is_complete_and_small(stored: &PasswordHash) -> bool {
    if stored.salt.is_none() || stored.hash.is_none() {
        return false;
    }
    // This reads the numbers in the same way as the check.
    let Ok(numbers) = Params::try_from(stored) else {
        return false;
    };
    let mut names = BTreeSet::new();
    let has_each_name_once = stored.params.iter().all(|(name, _)| names.insert(name));
    has_each_name_once && numbers.m_cost() <= MOST_MEMORY && numbers.t_cost() <= MOST_PASSES
}

/// A password from an old installation.
struct OldHash<'a> {
    rounds: NonZeroU32,
    salt: &'a str,
    hash: Vec<u8>,
}

impl<'a> OldHash<'a> {
    /// Returns nothing for another form, and for a text that would need too much
    /// time.
    fn read(stored: &'a str) -> Option<Self> {
        let mut parts = stored.strip_prefix(OLD_FORM)?.split('$');
        let rounds: NonZeroU32 = parts.next()?.parse().ok()?;
        let (salt, hash) = (parts.next()?, parts.next()?);
        let hash = STANDARD.decode(hash).ok()?;
        let is_in_limits = rounds.get() <= MOST_OLD_ROUNDS && hash.len() == OLD_LENGTH;
        (is_in_limits && parts.next().is_none()).then_some(Self { rounds, salt, hash })
    }

    /// Takes as long as the rounds of v3.6.3, also with fewer of them.
    fn matches(&self, password: &str) -> bool {
        let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
        let salt = self.salt.as_bytes();
        let result = pbkdf2::verify(
            algorithm,
            self.rounds,
            salt,
            password.as_bytes(),
            &self.hash,
        );
        let missing = OLD_ROUNDS.get().checked_sub(self.rounds.get());
        if let Some(missing) = missing.and_then(NonZeroU32::new) {
            spend(missing, password);
        }
        result.is_ok()
    }
}

/// Uses the time of a check in the old form. Nobody needs the result.
fn spend(rounds: NonZeroU32, password: &str) {
    let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
    pbkdf2::derive(algorithm, rounds, &[], password.as_bytes(), &mut [0; 32]);
}

/// What the database says about an account, or about a name without one.
#[derive(Default)]
pub(crate) struct Stored {
    /// The column `password_hash`, or nothing if there is no such account.
    pub text: Option<String>,
    pub is_active: bool,
    /// Whether any account has a password in the old form.
    pub has_old_forms: bool,
}

/// The result of a check.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Wrong,
    /// Every password is wrong, because Depaper does not check this text. The
    /// user needs a new password.
    Unreadable,
    Right,
    /// The password is right, but its stored text has an old form or old
    /// numbers. This is the text to store instead.
    RightInOldForm(Hash),
}

/// Compares a password with the stored text.
///
/// The time is about the same for a wrong password, an account without a
/// password, no account at all, and the right password of an inactive user, so
/// that nobody can find out which names exist. A wrong password in the old form
/// costs an old check and a new one. So if any account has this form, all of
/// these cost the same.
fn check(password: &str, stored: &Stored) -> Result<Check, Error> {
    let text = stored.text.as_deref();
    let text = text.filter(|text| !text.is_empty() && !text.starts_with('!'));
    let form = text.and_then(Form::read);
    if let Some(Form::Old(old)) = &form {
        let is_right = old.matches(password);
        let new = Hash::of(password)?;
        return Ok(match is_right {
            true => Check::RightInOldForm(new),
            false => Check::Wrong,
        });
    }
    let result = match &form {
        Some(Form::Argon(hash)) => matches(password, hash)?,
        _ => None,
    };
    let check = match (result, text) {
        (Some(true), Some(text)) if Hash::is_new_form(text) => Check::Right,
        (Some(true), _) => Check::RightInOldForm(Hash::of(password)?),
        (Some(false), _) => Check::Wrong,
        (None, _) => {
            // This takes as long as the check, and nobody uses the hash.
            Hash::of(password)?;
            match text {
                Some(_) => Check::Unreadable,
                None => Check::Wrong,
            }
        }
    };
    let gets_in = stored.is_active && matches!(check, Check::Right | Check::RightInOldForm(_));
    if stored.has_old_forms && !gets_in {
        spend(OLD_ROUNDS, password);
    }
    Ok(check)
}

/// Checks passwords on threads of their own, so that they do not stop other
/// requests.
#[derive(Clone, Debug)]
pub(crate) struct Passwords(Queue);

impl Passwords {
    pub fn new() -> Self {
        let processors = std::thread::available_parallelism().map_or(1, usize::from);
        Self::with_processors(processors)
    }

    fn with_processors(processors: usize) -> Self {
        Self(Queue::new(most_checks(processors)))
    }

    pub async fn hash(&self, password: String) -> Result<Hash, Error> {
        self.run(None, "", move || Hash::of(&password)).await?
    }

    /// `client` and `name` say who has to share the time of the processors. An
    /// account that does not exist must not change anything else, because it
    /// would tell which names exist.
    pub async fn check(
        &self,
        client: Option<IpAddr>,
        name: &str,
        password: String,
        stored: Stored,
    ) -> Result<Check, Error> {
        let work = move || check(&password, &stored);
        self.run(client, name, work).await?
    }

    async fn run<T: Send + 'static>(
        &self,
        client: Option<IpAddr>,
        name: &str,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Error> {
        let slot = self.0.slot(client, name).await?;
        // The thread goes on when the client is gone, so it keeps its slot.
        let work = move || {
            let result = work();
            drop(slot);
            result
        };
        tokio::task::spawn_blocking(work)
            .await
            .map_err(Error::PasswordCheck)
    }
}

/// Why nobody should use this password. `personal` has the names and the mail
/// address of the user.
pub fn problem(password: &str, personal: &[&str]) -> Option<Text> {
    if password.chars().count() < SHORTEST {
        return Some(Text::PasswordTooShort);
    }
    if password.chars().all(char::is_numeric) {
        return Some(Text::PasswordOnlyDigits);
    }
    let lowercase = password.to_lowercase();
    let mut common = COMMON.lines();
    if common.any(|common| common == lowercase) {
        return Some(Text::PasswordCommon);
    }
    if personal.iter().any(|text| is_similar(&lowercase, text)) {
        return Some(Text::PasswordSimilar);
    }
    None
}

/// Whether not much is left of the password without the personal text, a part
/// of the mail address or a word.
fn is_similar(password: &str, personal: &str) -> bool {
    let simple = |text: &str| -> String { text.chars().filter(|c| c.is_alphanumeric()).collect() };
    let (password, personal) = (simple(password), personal.to_lowercase());
    let words = personal.split(|c: char| !c.is_alphanumeric());
    // The part of a mail address before the `@` is often a name of two words.
    let parts = personal.split('@').chain([&*personal]);
    let mut words = words.map(str::to_owned).chain(parts.map(simple));
    words.any(|word| {
        word.chars().count() >= 3
            && password.contains(&word)
            && password.chars().count() - word.chars().count() < 4
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use ring::hmac;

    use super::*;
    use crate::random::random_text;

    /// The steps of PBKDF2 in RFC 8018 for two rounds and one block.
    fn old_form(password: &str) -> String {
        let salt = random_text().unwrap();
        let key = hmac::Key::new(hmac::HMAC_SHA256, password.as_bytes());
        let first = hmac::sign(&key, &[salt.as_bytes(), &1_u32.to_be_bytes()].concat());
        let second = hmac::sign(&key, first.as_ref());
        let rounds = first.as_ref().iter().zip(second.as_ref());
        let hash: Vec<u8> = rounds.map(|(first, second)| first ^ second).collect();
        format!("pbkdf2_sha256$2${salt}${}", STANDARD.encode(hash))
    }

    /// The form of a version with other numbers.
    fn with_numbers(password: &str, memory: u32, passes: u32, lanes: u32) -> String {
        let numbers = Params::new(memory, passes, lanes, None).unwrap();
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, numbers);
        let salt = random_bytes::<16>().unwrap();
        let hash = argon2.hash_password_with_salt(password.as_bytes(), &salt);
        hash.unwrap().to_string()
    }

    /// An active user with this stored text. Others have passwords in the old
    /// form.
    fn stored(text: &str) -> Stored {
        Stored {
            text: Some(text.into()),
            is_active: true,
            has_old_forms: true,
        }
    }

    #[test]
    fn a_password_matches_its_hash_only() {
        let password = random_text().unwrap();
        let hash = Hash::of(&password).unwrap();
        let check = |password: &str| check(password, &stored(hash.as_str())).unwrap();
        assert_eq!(check(&password), Check::Right);
        assert_eq!(check(&password[1..]), Check::Wrong);
        let empty = String::new();
        assert_eq!(check(&empty), Check::Wrong);
        let other = Hash::of(&password).unwrap();
        assert!(hash != other, "the salt is always the same");
    }

    #[test]
    fn a_right_password_gets_the_new_form() {
        let password = random_text().unwrap();
        for old in [
            old_form(&password),
            with_numbers(&password, 64, 1, 1),
            with_numbers(&password, MEMORY, 1, 4),
            with_numbers(&password, 64, MOST_PASSES, 1),
        ] {
            assert!(is_usable(&old), "{old}");
            let result = check(&password, &stored(&old)).unwrap();
            let Check::RightInOldForm(new) = result else {
                panic!("{old}: {result:?}");
            };
            let of_new = check(&password, &stored(new.as_str())).unwrap();
            assert_eq!(of_new, Check::Right);
            let of_wrong = check(&password[1..], &stored(&old)).unwrap();
            assert_eq!(of_wrong, Check::Wrong);
        }
    }

    #[test]
    fn a_text_that_is_no_hash_matches_nothing() {
        let (empty, text) = (String::new(), random_text().unwrap());
        let no_passwords = ["", "!", &format!("!{text}")];
        for (number, no_password) in no_passwords.into_iter().enumerate() {
            for password in [&empty, &text] {
                let result = check(password, &stored(no_password)).unwrap();
                assert_eq!(result, Check::Wrong, "number {number}");
            }
            assert!(!is_usable(no_password), "number {number}");
        }
        assert_eq!(check(&empty, &Stored::default()).unwrap(), Check::Wrong);

        for (number, unknown) in [
            &text,
            &format!("pbkdf2_sha256$0${text}$aaaa"),
            &format!("md5$1${text}${text}"),
            &format!("$scrypt$ln=17,r=8,p=1${text}${text}"),
            "$argon2id$v=19$m=64,t=1,p=1",
            &with_numbers(&text, 64, 1, 1).replace("v=19", "v=20"),
        ]
        .into_iter()
        .enumerate()
        {
            for password in [&empty, &text] {
                let result = check(password, &stored(unknown)).unwrap();
                assert_eq!(result, Check::Unreadable, "number {number}");
            }
            assert!(!is_usable(unknown), "number {number}");
        }
    }

    /// The password is right in all of them, but the check would need more
    /// memory or time than one sign-in may have.
    #[test]
    fn a_text_that_asks_for_too_much_is_not_checked() {
        let password = random_text().unwrap();
        let new = with_numbers(&password, 64, 1, 1);
        let with = |numbers: &str| new.replace("m=64,t=1,p=1", numbers);
        let too_many_passes = with_numbers(&password, 64, MOST_PASSES + 1, 1);
        let old = old_form(&password);
        let salt = random_text().unwrap();
        let mut hash = [0; 2 * OLD_LENGTH];
        let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
        let two = NonZeroU32::new(2).unwrap();
        pbkdf2::derive(
            algorithm,
            two,
            salt.as_bytes(),
            password.as_bytes(),
            &mut hash,
        );
        let long_hash = format!("{OLD_FORM}2${salt}${}", STANDARD.encode(hash));
        for (number, text) in [
            &with(&format!("m={},t=1,p=1", MOST_MEMORY + 1)),
            &with("m=64,t=4294967295,p=1"),
            &too_many_passes,
            // The check reads the last number of a name.
            &with("m=64,m=4294967295,t=1,p=1"),
            &with("m=64,t=1,t=4294967295,p=1"),
            &with("m=64,m=64,t=1,p=1"),
            &long_hash,
        ]
        .into_iter()
        .enumerate()
        {
            let start = Instant::now();
            let result = check(&password, &stored(text)).unwrap();
            assert_eq!(result, Check::Unreadable, "number {number}");
            assert!(start.elapsed() < Duration::from_secs(5), "number {number}");
        }
        let rounds = |rounds: u32| old.replacen("$2$", &format!("${rounds}$"), 1);
        assert!(OldHash::read(&rounds(MOST_OLD_ROUNDS)).is_some());
        for too_many in [MOST_OLD_ROUNDS + 1, u32::MAX] {
            assert!(OldHash::read(&rounds(too_many)).is_none(), "{too_many}");
        }
    }

    /// Only the shortest time of some runs counts, because the computer can have
    /// other work.
    #[test]
    fn who_does_not_get_in_always_waits_for_the_same_time() {
        let password = random_text().unwrap();
        let wrong = &password[1..];
        let (old, new) = (old_form(&password), Hash::of(&password).unwrap());
        let nobody = Stored {
            has_old_forms: true,
            ..Stored::default()
        };
        let inactive = |text: &str| Stored {
            is_active: false,
            ..stored(text)
        };
        let cases = [
            (wrong, nobody),
            (wrong, stored("!")),
            (wrong, stored("md5$")),
            (wrong, stored(&old)),
            (wrong, stored(new.as_str())),
            (&password, inactive(&old)),
            (&password, inactive(new.as_str())),
        ];
        let mut times = [Duration::MAX; 7];
        for _ in 0..5 {
            for ((password, stored), shortest) in cases.iter().zip(&mut times) {
                let start = Instant::now();
                check(password, stored).unwrap();
                *shortest = start.elapsed().min(*shortest);
            }
        }
        let (shortest, longest) = (times.iter().min().unwrap(), times.iter().max().unwrap());
        assert!(*longest < *shortest * 5 / 4, "{times:?}");
    }

    #[test]
    fn many_processors_do_not_need_more_memory() {
        for (processors, expected) in [(1, 1), (2, 1), (4, 2), (8, 4), (64, 4)] {
            assert_eq!(most_checks(processors), expected, "{processors}");
        }
    }

    #[test]
    fn weak_passwords_have_a_reason() {
        let random = random_text().unwrap();
        // Letters only, so that they are one word.
        let letters = random.replace(char::is_numeric, "x");
        let (first, last) = (&letters[..6], &letters[10..18]);
        let name = format!("{first}.{last}");
        let mail = format!("{first}@{last}.org");
        let personal = [name.as_str(), first, last, &mail];
        let digits = random.bytes().map(|byte| char::from(b'0' + byte % 10));
        let common = COMMON.lines().next().unwrap();
        for (what, weak) in [
            ("a short one", random[..7].to_owned()),
            ("digits", digits.collect()),
            ("a common one", common.to_uppercase()),
            ("the name without the dot", format!("{first}{last}")),
            ("a part of the name", format!("{}-99", last.to_uppercase())),
            ("a part of the address", format!("{last}.org")),
        ] {
            assert!(problem(&weak, &personal).is_some(), "{what}");
        }
        for (what, good) in [
            ("a random one", random.clone()),
            ("a sentence with the name", format!("{last} likes {last}")),
        ] {
            assert_eq!(problem(&good, &personal), None, "{what}");
        }
        assert_eq!(problem(&random, &["", &random[..1], "-"]), None);
    }

    /// A flood from one address, such as a proxy that the settings do not name.
    #[tokio::test]
    async fn a_right_password_gets_in_during_a_flood_of_wrong_ones() {
        let passwords = Passwords::with_processors(2);
        let proxy = Some([192, 0, 2, 1].into());
        let password = random_text().unwrap();
        let hash = Hash::of(&password).unwrap();
        let right = async |name| {
            let stored = stored(hash.as_str());
            let check = passwords.check(proxy, name, password.clone(), stored);
            check.await.unwrap() == Check::Right
        };
        let wrong = random_text().unwrap();
        let flood = |name: &'static str| {
            let (passwords, wrong) = (passwords.clone(), wrong.clone());
            tokio::spawn(async move {
                loop {
                    let nobody = Stored {
                        has_old_forms: true,
                        ..Stored::default()
                    };
                    let wrong = passwords.check(proxy, name, wrong.clone(), nobody);
                    // Some are refused, and the program goes on at once.
                    assert!(matches!(wrong.await, Ok(Check::Wrong) | Err(Error::Busy)));
                    tokio::task::yield_now().await;
                }
            })
        };
        let of_other_name: Vec<_> = (0..100).map(|_| flood("admin")).collect();
        tokio::task::yield_now().await;
        for _ in 0..3 {
            assert!(right("anna").await);
        }
        of_other_name
            .iter()
            .for_each(tokio::task::JoinHandle::abort);
        let of_same_name: Vec<_> = (0..20).map(|_| flood("anna")).collect();
        tokio::task::yield_now().await;
        assert!(right("anna").await);
        of_same_name.iter().for_each(tokio::task::JoinHandle::abort);

        // An app that loads many things at the same time.
        let (one, two, three) = tokio::join!(right("anna"), right("anna"), right("anna"));
        assert!(one && two && three);
    }
}
