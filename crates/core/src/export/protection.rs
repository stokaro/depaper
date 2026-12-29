//! Hash the manifest as it is written. Never sign a second reading of the target.

use std::{
    fs::File,
    io::{self, Write},
};

use ring::digest;
use serde_json::{Value, json};

use super::record::Record;
use crate::{BackupKey, Error, private_field, random::hexadecimal};

pub(super) struct Target {
    pub file: File,
    pub protection: Option<Protection>,
}

pub(super) struct Protection {
    key: BackupKey,
    settings: Value,
    hash: digest::Context,
}

impl Protection {
    pub fn new(phrase: &crate::Secret) -> Result<Self, Error> {
        let (key, settings) = BackupKey::fresh(phrase)?;
        Ok(Self {
            key,
            settings,
            hash: digest::Context::new(&digest::SHA256),
        })
    }

    /// Only the main manifest contains secret fields. Skip document text and
    /// other large records without copying them.
    pub fn protected(&self, record: &Record) -> Result<Option<Record>, Error> {
        if !record
            .fields
            .iter()
            .any(|(name, _)| private_field(record.model, name))
        {
            return Ok(None);
        }
        let mut protected = record.clone();
        for (name, field) in &mut protected.fields {
            if private_field(record.model, name) {
                let text = serde_json::to_string(field).expect("a manifest field is valid JSON");
                if text != "null" && text != "\"\"" {
                    let stored = self.key.close(record.model, record.id, name, text)?;
                    *field = json!({"__protected__":stored}).into();
                }
            }
        }
        Ok(Some(protected))
    }

    pub fn finish(mut self) -> Result<Value, Error> {
        let sum = hexadecimal(self.hash.finish().as_ref());
        self.settings["__manifest__"] = self
            .key
            .close("depaper.installation", 1, "manifest.json", sum)?
            .into();
        Ok(self.settings)
    }
}

impl Write for Target {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let written = self.file.write(data)?;
        if let Some(protection) = &mut self.protection {
            protection.hash.update(&data[..written]);
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
