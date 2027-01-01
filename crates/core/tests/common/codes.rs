//! The codes of an authenticator app and the recovery codes, as a user has them.

use ring::hmac;

use super::random_password;

const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// An authenticator app.
pub struct App(Vec<u8>);

impl App {
    pub fn random() -> Self {
        Self(random_password().into_bytes())
    }

    /// The app after the user has scanned the QR code.
    pub fn with_secret(secret: &str) -> Self {
        depaper_test_records::secret(secret);
        let bits: String = secret
            .bytes()
            .map(|letter| LETTERS.iter().position(|other| *other == letter))
            .map(|value| format!("{:05b}", value.unwrap()))
            .collect();
        let (bytes, _) = bits.as_bytes().as_chunks::<8>();
        let bytes = bytes.iter().map(|byte| {
            let byte = std::str::from_utf8(byte).unwrap();
            u8::from_str_radix(byte, 2).unwrap()
        });
        Self(bytes.collect())
    }

    pub fn secret(&self) -> String {
        let bits: String = self.0.iter().map(|byte| format!("{byte:08b}")).collect();
        let digits = bits.as_bytes().chunks(5).map(|five| {
            let five = format!("{:0<5}", std::str::from_utf8(five).unwrap());
            char::from(LETTERS[usize::from_str_radix(&five, 2).unwrap()])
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

/// The recovery codes of a user.
pub struct RecoveryCodes(String);

impl RecoveryCodes {
    pub fn random() -> Self {
        Self(random_password().chars().take(32).collect())
    }

    /// The codes as an old installation has them. `used` has one bit for each
    /// code that somebody has used already.
    pub fn stored(&self, used: u64) -> String {
        let seed = &self.0;
        format!(r#"{{"seed": "{seed}", "used_mask": {used}, "viewed_at": 1766470000.25}}"#)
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
