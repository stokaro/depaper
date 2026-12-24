use super::{Test, random_password};

#[path = "codes.rs"]
mod codes;

pub use codes::{App, RecoveryCodes};

impl App {
    /// Makes the app necessary for this user.
    pub async fn turn_on(test: &Test, user: i64) -> Self {
        let app = Self::random();
        test.sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) \
             VALUES ({user}, 'totp', '{{\"secret\": \"{}\"}}', 0)",
            app.secret()
        ))
        .await;
        app
    }
}

impl RecoveryCodes {
    /// Stores the codes as an old installation has them. `used` has one bit for
    /// each code that somebody has used already.
    pub async fn add(test: &Test, user: i64, used: u64) -> Self {
        let codes = Self::random();
        let stored = codes.stored(used);
        test.sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) VALUES \
             ({user}, 'recovery_codes', '{stored}', 0)"
        ))
        .await;
        codes
    }
}
