//! The protected fields of an export of paperless-ngx v3.6.3. See #213 and
//! <https://github.com/fernet/spec/blob/master/Spec.md>.
//!
//! Only the value has a signature. The rest of the backup must come from a trusted source.

use std::num::NonZeroU32;

use aes::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use base64::{Engine, engine::general_purpose::URL_SAFE};
use ring::{hmac, pbkdf2};
use serde::Deserialize;

use crate::{Secret, mail_account, secret::Seal};

/// The file sets the cost. Allow some growth above the million rounds used by v3.6.3.
const MAX_ROUNDS: u32 = 2_000_000;

/// The key of one backup. It never goes to the temporary database.
pub struct ExportKey {
    backup: [u8; 32],
    destination: Option<Seal>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameters {
    #[serde(rename = "__key_algo__")]
    algorithm: String,
    #[serde(rename = "__key_iters__")]
    rounds: u64,
    #[serde(rename = "__key_size__")]
    bytes: u32,
    #[serde(rename = "__salt_hex__")]
    salt: String,
}

/// No field value, passphrase or untrusted parameter belongs in these messages.
#[derive(Debug, thiserror::Error)]
pub enum ProtectedFieldError {
    #[error("unsupported or damaged encryption settings in metadata.json")]
    Settings,
    #[error("the number of key iterations must be between 1 and {MAX_ROUNDS}")]
    Iterations,
    #[error("the passphrase is wrong or a protected field is damaged")]
    CannotRead,
    #[error("cannot protect the imported mail account with this installation's secret key")]
    CannotStore,
}

use ProtectedFieldError::{CannotRead, CannotStore, Iterations, Settings};

/// The export writes both the salt and the bytes of a Fernet token as hexadecimal text.
fn bytes(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

impl ExportKey {
    /// Use a separate label for Depaper archives. Only the key derivation
    /// parameters are shared with the older format.
    pub(crate) fn backup_seal(&self) -> Seal {
        Seal::new(&format!(
            "Depaper backup 1:{}",
            URL_SAFE.encode(self.backup)
        ))
    }

    /// Read and bound all parameters before starting the expensive operation.
    pub fn from_metadata(
        settings: &serde_json::Value,
        phrase: &Secret,
        destination: Option<&str>,
    ) -> Result<Self, ProtectedFieldError> {
        let (rounds, salt) = Self::parameters(settings)?;
        let mut key = [0; 32];
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            rounds,
            &salt,
            phrase.expose().as_bytes(),
            &mut key,
        );
        Ok(Self {
            backup: key,
            destination: destination.map(Seal::new),
        })
    }

    /// Even a recovery without credentials must recognize the format.
    pub fn validate(settings: &serde_json::Value) -> Result<(), ProtectedFieldError> {
        Self::parameters(settings).map(drop)
    }

    fn parameters(
        settings: &serde_json::Value,
    ) -> Result<(NonZeroU32, Vec<u8>), ProtectedFieldError> {
        let parameters = Parameters::deserialize(settings).map_err(|_| Settings)?;
        if parameters.algorithm != "pbkdf2_sha256"
            || parameters.bytes != 32
            || parameters.salt.len() != 32
        {
            return Err(Settings);
        }
        let rounds = u32::try_from(parameters.rounds)
            .ok()
            .filter(|n| *n <= MAX_ROUNDS)
            .and_then(NonZeroU32::new)
            .ok_or(Iterations)?;
        let salt = bytes(&parameters.salt).ok_or(Settings)?;
        Ok((rounds, salt))
    }

    fn open(&self, field: &str) -> Result<Secret, ProtectedFieldError> {
        if field.is_empty() {
            return Ok(Secret::new(String::new()));
        }
        let text = bytes(field).ok_or(CannotRead)?;
        let mut token = URL_SAFE.decode(text).map_err(|_| CannotRead)?;
        // Version, timestamp, IV, at least one block with padding and the authentication tag.
        const HEADER: usize = 1 + 8 + 16;
        const TAG: usize = 32;
        if token.len() < HEADER + 16 + TAG || token[0] != 0x80 {
            return Err(CannotRead);
        }
        // Authenticate the complete frame before decryption. Backups have no expiry date.
        let length = token.len() - TAG;
        let (signed, tag) = token.split_at_mut(length);
        let signing = hmac::Key::new(hmac::HMAC_SHA256, &self.backup[..16]);
        hmac::verify(&signing, signed, tag).map_err(|_| CannotRead)?;
        let (header, content) = signed.split_at_mut(HEADER);
        let cipher =
            cbc::Decryptor::<aes::Aes128>::new_from_slices(&self.backup[16..], &header[9..])
                .map_err(|_| CannotRead)?;
        let clear = cipher
            .decrypt_padded::<Pkcs7>(content)
            .map_err(|_| CannotRead)?;
        Ok(Secret::new(
            String::from_utf8(clear.to_vec()).map_err(|_| CannotRead)?,
        ))
    }

    /// Check a provider token even though Depaper never keeps the token.
    pub fn check_token(&self, field: &str) -> Result<(), ProtectedFieldError> {
        self.open(field).map(drop)
    }

    /// Replace the encryption of the export with that of the receiving server in memory.
    /// The caller can now stage the value like any other text.
    pub fn mail_secret(
        &self,
        id: i64,
        column: &str,
        server: (&str, Option<i32>, i32),
        field: &str,
    ) -> Result<String, ProtectedFieldError> {
        let secret = self.open(field)?;
        let place = mail_account::place(id, column, server);
        self.destination
            .as_ref()
            .ok_or(CannotStore)?
            .close(&secret, &place)
            .map_err(|_| CannotStore)
    }
}
