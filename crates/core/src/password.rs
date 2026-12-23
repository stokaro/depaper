//! Passwords: the form in the database, the check, and the rules for new ones.
//!
//! The form is the one of the reference, `pbkdf2_sha256$<rounds>$<salt>$<hash>`,
//! for new passwords too. So a user can go back to the reference with the
//! same database content.

use std::net::IpAddr;
use std::num::NonZeroU32;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::pbkdf2;

use crate::Error;
use crate::queue::Queue;
use crate::random::random_text;

const ALGORITHM: &str = "pbkdf2_sha256";

/// The number of the reference in v3.6.3. One check needs about 0.2 seconds of
/// a fast processor.
const ROUNDS: NonZeroU32 = NonZeroU32::new(1_000_000).unwrap();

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
        let salt = random_text()?;
        let mut hash = [0; 32];
        derive(ROUNDS, &salt, password, &mut hash);
        let hash = STANDARD.encode(hash);
        Ok(Self(format!("{ALGORITHM}${ROUNDS}${salt}${hash}")))
    }
}

impl std::fmt::Debug for Hash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("(hidden)")
    }
}

fn derive(rounds: NonZeroU32, salt: &str, password: &str, hash: &mut [u8]) {
    let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
    pbkdf2::derive(
        algorithm,
        rounds,
        salt.as_bytes(),
        password.as_bytes(),
        hash,
    );
}

/// Compares a password with the stored text. The time is about the same for a
/// wrong password, an account without a password, and no account at all
/// (`None`), so that nobody can find out which names exist.
fn matches(password: &str, stored: Option<&str>) -> bool {
    let parts = stored.and_then(|stored| {
        let mut parts = stored.split('$');
        let algorithm = parts.next()?;
        let rounds: NonZeroU32 = parts.next()?.parse().ok()?;
        let (salt, hash) = (parts.next()?, parts.next()?);
        let hash = STANDARD.decode(hash).ok()?;
        (algorithm == ALGORITHM && parts.next().is_none()).then_some((rounds, salt, hash))
    });
    let mut unused = [0; 32];
    let Some((rounds, salt, hash)) = parts else {
        if stored.is_some_and(|stored| !stored.is_empty() && !stored.starts_with('!')) {
            tracing::warn!(
                "an account has a password in a form that Depaper does not know; \
                 an administrator has to set a new one"
            );
        }
        // This only takes time, so every salt is as good as another.
        derive(ROUNDS, ALGORITHM, password, &mut unused);
        return false;
    };
    let result = pbkdf2::verify(
        pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        salt.as_bytes(),
        password.as_bytes(),
        &hash,
    );
    if let Some(missing) = ROUNDS
        .get()
        .checked_sub(rounds.get())
        .and_then(NonZeroU32::new)
    {
        derive(missing, salt, password, &mut unused);
    }
    result.is_ok()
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
        // The other half stays for everything else.
        Self(Queue::new(processors.div_ceil(2)))
    }

    pub async fn hash(&self, password: String) -> Result<Hash, Error> {
        self.run(None, "", move || Hash::of(&password)).await?
    }

    /// `client` and `name` say who has to share the time of the processors.
    /// `stored` is `None` if there is no such account. That must not change
    /// anything else, because it would tell which names exist.
    pub async fn matches(
        &self,
        client: Option<IpAddr>,
        name: &str,
        password: String,
        stored: Option<String>,
    ) -> Result<bool, Error> {
        self.run(client, name, move || matches(&password, stored.as_deref()))
            .await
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
pub fn problem(password: &str, personal: &[&str]) -> Option<&'static str> {
    if password.chars().count() < SHORTEST {
        return Some("A password needs at least 8 characters.");
    }
    if password.chars().all(char::is_numeric) {
        return Some("A password needs something else than digits.");
    }
    let lowercase = password.to_lowercase();
    let mut common = COMMON.lines();
    if common.any(|common| common == lowercase) {
        return Some("Many people use this password. Choose another one.");
    }
    if personal.iter().any(|text| is_similar(&lowercase, text)) {
        return Some("This password is too similar to the name or the mail address.");
    }
    None
}

/// Whether not much is left of the password without the personal text or a
/// word of it.
fn is_similar(password: &str, personal: &str) -> bool {
    let simple = |text: &str| -> String { text.chars().filter(|c| c.is_alphanumeric()).collect() };
    let (password, personal) = (simple(password), personal.to_lowercase());
    let words = personal.split(|c: char| !c.is_alphanumeric());
    let mut words = words.map(str::to_owned).chain([simple(&personal)]);
    words.any(|word| {
        word.chars().count() >= 3
            && password.contains(&word)
            && password.chars().count() - word.chars().count() < 4
    })
}

#[cfg(test)]
mod tests {
    use ring::hmac;

    use super::*;

    #[test]
    fn a_password_matches_its_hash_only() {
        let password = random_text().unwrap();
        let hash = Hash::of(&password).unwrap();
        assert!(matches(&password, Some(hash.as_str())));
        assert!(!matches(&password[1..], Some(hash.as_str())));
        let empty = String::new();
        assert!(!matches(&empty, Some(hash.as_str())));
        let other = Hash::of(&password).unwrap();
        assert!(hash != other, "the salt is always the same");
    }

    /// The steps of PBKDF2 in RFC 8018 for two rounds and one block.
    #[test]
    fn the_hash_is_the_common_algorithm() {
        let (password, salt) = (random_text().unwrap(), random_text().unwrap());
        let key = hmac::Key::new(hmac::HMAC_SHA256, password.as_bytes());
        let first = hmac::sign(&key, &[salt.as_bytes(), &1_u32.to_be_bytes()].concat());
        let second = hmac::sign(&key, first.as_ref());
        let rounds = first.as_ref().iter().zip(second.as_ref());
        let hash: Vec<u8> = rounds.map(|(first, second)| first ^ second).collect();
        let stored = format!("pbkdf2_sha256$2${salt}${}", STANDARD.encode(hash));
        assert!(matches(&password, Some(&stored)));
    }

    #[test]
    fn a_text_that_is_no_hash_matches_nothing() {
        let (empty, text) = (String::new(), random_text().unwrap());
        for (number, stored) in [
            "",
            "!",
            &format!("!{text}"),
            &text,
            &format!("pbkdf2_sha256$0${text}$aaaa"),
            &format!("md5$1${text}${text}"),
        ]
        .into_iter()
        .enumerate()
        {
            for password in [&empty, &text] {
                assert!(!matches(password, Some(stored)), "number {number}");
            }
        }
        assert!(!matches(&empty, None));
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
        let stored = Hash::of(&password).unwrap().as_str().to_owned();
        let right = async |name| {
            let check = passwords.matches(proxy, name, password.clone(), Some(stored.clone()));
            check.await.unwrap()
        };
        let wrong = random_text().unwrap();
        let flood = |name: &'static str| {
            let (passwords, wrong) = (passwords.clone(), wrong.clone());
            tokio::spawn(async move {
                loop {
                    let wrong = passwords.matches(proxy, name, wrong.clone(), None);
                    // Some are refused, and the program goes on at once.
                    assert!(!wrong.await.unwrap_or(false));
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
