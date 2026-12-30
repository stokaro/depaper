//! Opt-in PGP/MIME import. Only this process starts GnuPG. The isolated
//! MIME reader receives neither its configuration nor the agent socket.

use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use depaper_processing::{EncryptedMail, Stop};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use super::known::letter_of;
use super::row::Letter;
use super::{Mailroom, Tried, Trouble};
use crate::import::{Incoming, blocking};

#[derive(Clone)]
pub(super) struct Decryptor {
    home: Option<PathBuf>,
}

impl Mailroom {
    /// Enable decryption with the keyring chosen on this host. An explicitly
    /// configured directory must never fall back to a different keyring.
    #[must_use]
    pub fn with_decryption(mut self, home: Option<PathBuf>) -> Self {
        if home.as_ref().is_some_and(|path| !path.is_dir()) {
            tracing::warn!(
                "PAPERLESS_EMAIL_GNUPG_HOME is not a directory. Mail decryption is off."
            );
            return self;
        }
        self.decryptor = Some(Decryptor { home });
        self
    }

    pub(super) async fn open_mail(
        &self,
        mail: Box<Incoming>,
        limit: u64,
    ) -> Tried<(Box<Incoming>, Option<Letter>)> {
        let Some(decryptor) = &self.decryptor else {
            return Ok((mail, None));
        };
        let imports = self.imports.clone();
        let path = mail.path().to_owned();
        let envelope = blocking(move || {
            imports
                .processing()
                .encrypted_mail(&path, &imports.settings().time_zone, &Stop::new())
        })
        .await
        .map_err(|_| Trouble::Decryption)?;
        let Some(envelope) = envelope else {
            return Ok((mail, None));
        };
        let letter = letter_of(&envelope.outer, &self.imports.settings().time_zone);
        let opened =
            tokio::time::timeout(Duration::from_secs(60), decryptor.open(&envelope, limit)).await;
        if !matches!(opened, Ok(Ok(true))) {
            return Err(Trouble::Decryption);
        }
        let imports = self.imports.clone();
        let message = blocking(move || {
            imports
                .processing()
                .decrypted_mail(envelope, limit, &Stop::new())
        })
        .await
        .map_err(|_| Trouble::Decryption)?;
        Ok((self.imports.take_in(message).await?, Some(letter)))
    }
}

impl Decryptor {
    async fn open(&self, envelope: &EncryptedMail, limit: u64) -> io::Result<bool> {
        let (input, output) = envelope.streams()?;
        let mut command = Command::new("gpg");
        command.env_clear();
        for name in ["HOME", "PATH", "GNUPGHOME"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        if let Some(home) = &self.home {
            command.arg("--homedir").arg(home);
        }
        // Keep all user-controlled values and file names out of the
        // arguments. Only machine status goes to the private pipe.
        let mut process = command
            .args([
                "--no-options",
                "--batch",
                "--no-tty",
                "--pinentry-mode",
                "error",
                "--no-auto-key-retrieve",
                "--disable-dirmngr",
                "--logger-file",
                "/dev/null",
                "--status-fd",
                "2",
                "--output",
                "-",
                "--max-output",
            ])
            .arg(limit.to_string())
            .arg("--decrypt")
            .stdin(input)
            .stdout(output)
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        // Never log any of these lines. They can contain identifying data.
        let mut status = Vec::new();
        const MAX_STATUS: u64 = 64 << 10;
        process
            .stderr
            .take()
            .expect("piped status")
            .take(MAX_STATUS + 1)
            .read_to_end(&mut status)
            .await?;
        if status.len() as u64 > MAX_STATUS {
            return Ok(false);
        }
        let done = process.wait().await?;
        Ok(done.success()
            && status
                .split(|byte| *byte == b'\n')
                .any(|line| line == b"[GNUPG:] DECRYPTION_OKAY"))
    }
}
