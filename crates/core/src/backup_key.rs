//! Format 3 protects individual values, including their record and column.
//! Authenticate the main manifest too. Otherwise a missing value would look
//! like a legitimate empty one and a changed address could receive a password.

use serde_json::{Value, json};

use crate::{
    Error, Secret,
    configuration::{CONFIGURATION, Form},
    protected::{ExportKey, ProtectedFieldError},
    random::{hexadecimal, random_bytes},
    secret::{Place, Seal, is_sealed},
};

const CIPHER: &str = "depaper-aes256-gcm-v1";

/// Only Depaper's manifest uses these names. Every other field stays readable.
pub fn private_field(model: &str, name: &str) -> bool {
    match model {
        "paperless.applicationconfiguration" => CONFIGURATION.contains(&(name, Form::Secret)),
        "paperless_mail.mailaccount" => matches!(name, "password" | "refresh_token"),
        "documents.workflowaction" => name == "passwords",
        "documents.workflowactionwebhook" => matches!(name, "headers" | "url" | "params" | "body"),
        "mfa.authenticator" => name == "data",
        "socialaccount.socialaccount" => name == "extra_data",
        "documents.sharelink" => name == "slug",
        "documents.sharelinkbundle" => matches!(name, "slug" | "file_path"),
        _ => false,
    }
}

/// A key for one export, independent of the installation's stored credentials.
pub struct BackupKey(Seal);

/// Re-seal credentials before the temporary database gets the first row.
pub struct BackupDestination(Seal);

impl BackupDestination {
    pub fn new(key: &str) -> Self {
        Self(Seal::new(key))
    }

    pub fn mail(
        &self,
        id: i64,
        name: &str,
        server: (&str, Option<i32>, i32),
        password: &Secret,
    ) -> Result<String, Error> {
        self.0
            .close(password, &crate::mail_account::place(id, name, server))
    }

    pub fn configuration(&self, name: &str, text: &Secret) -> Result<String, Error> {
        self.0.close(text, &crate::configuration::key_place(name))
    }

    pub fn workflow(&self, id: i64, url: Option<&str>, values: &Value) -> Result<Value, Error> {
        crate::workflow::restored_secrets(&self.0, id, url, values)
    }
}

impl BackupKey {
    fn derive(parameters: &Value, phrase: &Secret) -> Result<Self, ProtectedFieldError> {
        let key = ExportKey::from_metadata(parameters, phrase, None)?;
        Ok(Self(key.backup_seal()))
    }

    pub(crate) fn fresh(phrase: &Secret) -> Result<(Self, Value), Error> {
        let mut settings = json!({
            "__key_algo__": "pbkdf2_sha256",
            "__key_size__": 32,
            "__key_iters__": 1_000_000,
            "__salt_hex__": hexadecimal(&random_bytes::<16>()?),
        });
        let key = Self::derive(&settings, phrase).expect("fixed backup parameters");
        settings["__cipher__"] = CIPHER.into();
        Ok((key, settings))
    }

    /// Recovery can recognize the format, but cannot verify the checksum.
    pub fn recognizes(settings: &Value) -> bool {
        let Ok((parameters, check)) = Self::parameters(settings) else {
            return false;
        };
        check.as_str().is_some_and(is_sealed) && ExportKey::validate(&parameters).is_ok()
    }

    fn parameters(settings: &Value) -> Result<(Value, Value), ProtectedFieldError> {
        let mut parameters = settings.clone();
        let fields = parameters
            .as_object_mut()
            .ok_or(ProtectedFieldError::Settings)?;
        if fields.remove("__cipher__").as_ref().and_then(Value::as_str) != Some(CIPHER) {
            return Err(ProtectedFieldError::Settings);
        }
        let check = fields
            .remove("__manifest__")
            .ok_or(ProtectedFieldError::Settings)?;
        Ok((parameters, check))
    }

    /// Check the passphrase even if no record has credentials. The caller must
    /// compare the returned checksum with the bytes used for staging.
    pub fn from_metadata(
        settings: &Value,
        phrase: &Secret,
    ) -> Result<(Self, String), ProtectedFieldError> {
        let (parameters, check) = Self::parameters(settings)?;
        let key = Self::derive(&parameters, phrase)?;
        let sum = key.open(
            "depaper.installation",
            1,
            "manifest.json",
            check.as_str().ok_or(ProtectedFieldError::Settings)?,
        )?;
        Ok((key, sum.expose().to_owned()))
    }

    pub(crate) fn close(
        &self,
        model: &str,
        id: i64,
        name: &str,
        text: String,
    ) -> Result<String, Error> {
        self.0
            .close(&Secret::new(text), &Place::new(model, id, name, &[]))
    }

    /// Unlike an old row from a takeover, this must always be encrypted.
    pub fn open(
        &self,
        model: &str,
        id: i64,
        name: &str,
        text: &str,
    ) -> Result<Secret, ProtectedFieldError> {
        if !is_sealed(text) {
            return Err(ProtectedFieldError::CannotRead);
        }
        self.0
            .open(text, &Place::new(model, id, name, &[]))
            .map_err(|_| ProtectedFieldError::CannotRead)
    }
}
