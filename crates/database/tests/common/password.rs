//! Passwords for the tests, also for the unit tests of the crates.

use uuid::Uuid;

/// How many characters look the same in a URL, in debug output and in SQL.
const PLAIN: usize = 32;

/// Returns another password at each call. It begins with letters and digits,
/// and then has every special character of ASCII in a random order, because
/// the passwords of real installations contain such characters.
pub fn random_password() -> String {
    let mut special: Vec<char> = ('!'..='~').filter(char::is_ascii_punctuation).collect();
    special.sort_by_cached_key(|_| Uuid::new_v4());
    let password = Uuid::new_v4().simple().to_string() + &String::from_iter(special);
    // `cargo xtask check` looks for it in all logs and answers of the run.
    depaper_test_records::secret(&password);
    password
}

/// Whether a text contains the password, also in an encoded form.
#[allow(dead_code, reason = "not every test file needs it")]
pub fn reveals(text: &str, password: &str) -> bool {
    text.contains(&password[..PLAIN])
}
