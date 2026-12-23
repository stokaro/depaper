use ring::hmac;

use super::{Test, random_password};

/// An authenticator app.
pub struct App(Vec<u8>);

impl App {
    /// Makes the app necessary for this user.
    pub async fn turn_on(test: &Test, user: i64) -> Self {
        let app = Self(random_password().into_bytes());
        test.sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) \
             VALUES ({user}, 'totp', '{{\"secret\": \"{}\"}}', 0)",
            app.secret()
        ))
        .await;
        app
    }

    fn secret(&self) -> String {
        let bits: String = self.0.iter().map(|byte| format!("{byte:08b}")).collect();
        let letters: Vec<char> = ('A'..='Z').chain('2'..='7').collect();
        let digits = bits.as_bytes().chunks(5).map(|five| {
            let five = format!("{:0<5}", std::str::from_utf8(five).unwrap());
            letters[usize::from_str_radix(&five, 2).unwrap()]
        });
        digits.collect()
    }

    /// The code some steps of 30 seconds later.
    pub fn code(&self, steps: i64) -> String {
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let step = now.cast_signed() / 30 + steps;
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &self.0);
        let hash = hmac::sign(&key, &step.to_be_bytes());
        let hash = hash.as_ref();
        let start = usize::from(hash[19] % 16);
        let number = u32::from_be_bytes(hash[start..start + 4].try_into().unwrap());
        format!("{:06}", number % (1 << 31) % 1_000_000)
    }
}

/// The recovery codes of a user, stored as an old installation has them.
pub struct RecoveryCodes(String);

impl RecoveryCodes {
    /// `used` has one bit for each code that somebody has used already.
    pub async fn add(test: &Test, user: i64, used: u64) -> Self {
        let seed: String = random_password().chars().take(32).collect();
        test.sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) VALUES \
             ({user}, 'recovery_codes', '{{\"seed\": \"{seed}\", \"used_mask\": {used}, \
             \"viewed_at\": 1766470000.25}}', 0)"
        ))
        .await;
        Self(seed)
    }

    /// One of the ten codes. The first one has the number 0.
    pub fn code(&self, number: usize) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, self.0.as_bytes());
        let text: String = (0..=number).map(|before| format!("{before:3},")).collect();
        let hash = hmac::sign(&key, text.as_bytes());
        let start = u32::from_be_bytes(hash.as_ref()[..4].try_into().unwrap());
        format!("{:08}", start % 100_000_000)
    }
}
