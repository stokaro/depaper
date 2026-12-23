//! Passwords: the form in the database, the check, and the rules for new ones.
//!
//! The form is the one of the reference, `pbkdf2_sha256$<rounds>$<salt>$<hash>`,
//! for new passwords too. So a user can go back to the reference with the
//! same database content.

use std::collections::HashMap;
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::pbkdf2;
use tokio::sync::Semaphore;

use crate::Error;
use crate::random::random_text;

const ALGORITHM: &str = "pbkdf2_sha256";

/// The number of the reference in v3.6.3. One check needs about 0.2 seconds of
/// a fast processor.
const ROUNDS: NonZeroU32 = NonZeroU32::new(1_000_000).unwrap();

/// How many checks can wait for each one that runs.
const WAITING: usize = 8;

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

/// Checks passwords on threads of their own. The number of checks at the same
/// time and of the waiting ones is limited, so that many wrong passwords
/// neither stop other requests nor fill the memory. One client gets half of the
/// places, so the others can still sign in.
#[derive(Clone, Debug)]
pub(crate) struct Passwords {
    places: Arc<Semaphore>,
    running: Arc<Semaphore>,
    clients: Clients,
    most_of_client: usize,
}

/// How many places each client has now.
type Clients = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// One place of a client, until it is dropped.
struct PlaceOfClient(Clients, IpAddr);

impl PlaceOfClient {
    fn new(clients: &Clients, client: IpAddr, most: usize) -> Result<Self, Error> {
        let mut places = clients.lock().unwrap_or_else(PoisonError::into_inner);
        let count = places.entry(client).or_default();
        if *count >= most {
            return Err(Error::Busy);
        }
        *count += 1;
        Ok(Self(Arc::clone(clients), client))
    }
}

impl Drop for PlaceOfClient {
    fn drop(&mut self) {
        let mut places = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = places.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                places.remove(&self.1);
            }
        }
    }
}

impl Passwords {
    pub fn new() -> Self {
        // The other half of the processor stays for everything else.
        let processors = std::thread::available_parallelism().map_or(1, usize::from);
        let running = processors.div_ceil(2);
        let places = running * (WAITING + 1);
        Self {
            places: Arc::new(Semaphore::new(places)),
            running: Arc::new(Semaphore::new(running)),
            clients: Clients::default(),
            most_of_client: places / 2,
        }
    }

    pub async fn hash(&self, password: String) -> Result<Hash, Error> {
        self.run(None, move || Hash::of(&password)).await?
    }

    /// `stored` is `None` if there is no such account.
    pub async fn matches(
        &self,
        password: String,
        stored: Option<String>,
        client: Option<IpAddr>,
    ) -> Result<bool, Error> {
        self.run(client, move || matches(&password, stored.as_deref()))
            .await
    }

    async fn run<T: Send + 'static>(
        &self,
        client: Option<IpAddr>,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Error> {
        let of_client = client
            .map(|client| PlaceOfClient::new(&self.clients, client, self.most_of_client))
            .transpose()?;
        let place = Arc::clone(&self.places)
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let running = Arc::clone(&self.running)
            .acquire_owned()
            .await
            .map_err(|_| Error::Busy)?;
        // The thread goes on when the client is gone, so it keeps its place.
        let work = move || {
            let result = work();
            drop((of_client, place, running));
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
        for stored in [
            "",
            "!",
            &format!("!{text}"),
            &text,
            &format!("pbkdf2_sha256$0${text}$aaaa"),
            &format!("md5$1${text}${text}"),
        ] {
            for password in [empty.as_str(), &text, stored] {
                assert!(!matches(password, Some(stored)), "{stored}");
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
        for weak in [
            random[..7].to_owned(),
            digits.collect(),
            COMMON.lines().next().unwrap().to_uppercase(),
            format!("{first}{last}"),
            format!("{}-99", last.to_uppercase()),
            format!("{last}.org"),
        ] {
            assert!(problem(&weak, &personal).is_some(), "{weak}, {personal:?}");
        }
        for good in [random.clone(), format!("{last} likes {last}")] {
            assert_eq!(problem(&good, &personal), None, "{good}, {personal:?}");
        }
        assert_eq!(problem(&random, &["", &random[..1], "-"]), None);
    }

    #[tokio::test]
    async fn too_many_checks_are_refused_and_not_kept() {
        let passwords = Passwords::new();
        let limit = passwords.places.available_permits();
        let waiting: Vec<_> = (0..limit)
            .map(|_| Arc::clone(&passwords.places).try_acquire_owned().unwrap())
            .collect();
        let client = Some([192, 0, 2, 1].into());
        let check = async || passwords.matches(String::new(), None, client).await;
        assert!(matches!(check().await, Err(Error::Busy)));
        drop(waiting);
        assert!(!check().await.unwrap());
        assert_eq!(passwords.places.available_permits(), limit);
        assert!(passwords.clients.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn one_client_leaves_places_for_the_others() {
        let passwords = Passwords::new();
        let [one, other] = [1, 2].map(|last| IpAddr::from([192, 0, 2, last]));
        let of_one: Vec<_> = (0..passwords.places.available_permits())
            .map_while(|_| {
                let most = passwords.most_of_client;
                PlaceOfClient::new(&passwords.clients, one, most).ok()
            })
            .collect();
        assert!(of_one.len() < passwords.places.available_permits());
        let check = async |client| passwords.matches(String::new(), None, Some(client)).await;
        assert!(matches!(check(one).await, Err(Error::Busy)));
        assert!(!check(other).await.unwrap());
        drop(of_one);
        assert!(!check(one).await.unwrap());
    }
}
