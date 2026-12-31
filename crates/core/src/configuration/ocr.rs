//! Read the worker's destination, local approval and key together for
//! each document. Keep the key and service address out of client status.

use depaper_config::RemoteOcr;
use serde_json::Value;
use url::Url;

use super::remote::ORIGIN;
use super::{Form, InUse, Saved, ValueSource, key_place};
use crate::secret::Secret;
use crate::{Archive, Error, Imports};

const ENGINE: &str = "remote_ocr_engine";
const KEY: &str = "remote_ocr_api_key";
const ENDPOINT: &str = "remote_ocr_endpoint";
const MODE: &str = "remote_ocr_mode";

pub(crate) struct OcrService {
    pub endpoint: Url,
    pub key: Secret,
    pub allow_internal: bool,
}

pub(crate) struct RemoteReading {
    pub workflow_only: bool,
    pub service: Result<OcrService, &'static str>,
}

impl Imports {
    /// Public client capabilities. An administrator sees the reason for
    /// an inactive service in the application configuration.
    pub async fn remote_ocr_status(&self) -> Result<(bool, &'static str), Error> {
        let saved = self.archive().saved_configuration().await?;
        let choice = self.remote_reading(&saved);
        Ok((choice.service.is_ok(), choice.mode()))
    }

    pub(crate) fn remote_reading(&self, saved: &Saved) -> RemoteReading {
        let base = &self.settings().remote_ocr;
        let mode = saved.text(MODE);
        let workflow_only = match mode.as_deref() {
            None => base.workflow_only,
            Some("always") => false,
            Some("workflow_only") => true,
            Some(_) => {
                return RemoteReading {
                    workflow_only: true,
                    service: Err("invalid_settings"),
                };
            }
        };
        let service = saved.ocr_service(self.archive(), base, workflow_only);
        RemoteReading {
            workflow_only,
            service,
        }
    }
}

impl RemoteReading {
    pub(crate) fn for_document(self, requested: bool) -> Option<OcrService> {
        if self.workflow_only && !requested {
            return None;
        }
        match self.service {
            Ok(service) => Some(service),
            Err(reason) => {
                if requested {
                    tracing::warn!(
                        reason,
                        "remote OCR is not active, reading the document locally"
                    );
                }
                None
            }
        }
    }

    pub(super) fn mode(&self) -> &'static str {
        if self.workflow_only {
            "workflow_only"
        } else {
            "always"
        }
    }
}

impl Saved {
    fn saved_key(&self) -> Option<&str> {
        self.0
            .get(KEY)
            .filter(|text| !Form::Secret.shown(text).is_null())
            .map(String::as_str)
    }

    fn ocr_service(
        &self,
        archive: &Archive,
        base: &RemoteOcr,
        workflow_only: bool,
    ) -> Result<OcrService, &'static str> {
        let enabled = match self.text(ENGINE).as_deref() {
            Some("azureai") => true,
            None => base.azure,
            Some(_) => return Err("invalid_settings"),
        };
        if !enabled {
            return Err("disabled");
        }
        let address = self.text(ENDPOINT);
        let endpoint = match &address {
            Some(text) => Url::parse(text)
                .ok()
                .filter(RemoteOcr::accepts)
                .ok_or("invalid_settings")?,
            None => base.endpoint.clone().ok_or("incomplete")?,
        };
        let saved = self.saved_key();
        if saved.is_none() && base.api_key.is_none() {
            return Err("incomplete");
        }
        if !base.approves(&endpoint, workflow_only) {
            return Err("approval_required");
        }
        // A restart can change inherited settings without passing through
        // validation of the configuration form. Never move a key with them.
        let key = if let Some(text) = saved {
            let origin = address
                .or_else(|| self.text(ORIGIN))
                .and_then(|text| Url::parse(&text).ok())
                .map(|url| url.origin());
            if origin != Some(endpoint.origin()) {
                return Err("key_required");
            }
            let opened = archive
                .seal()
                .ok()
                .and_then(|seal| seal.open(text, &key_place(KEY)).ok())
                .ok_or("key_required")?;
            Secret::new(serde_json::from_str(opened.expose()).map_err(|_| "key_required")?)
        } else {
            if base.endpoint.as_ref().map(Url::origin) != Some(endpoint.origin()) {
                return Err("key_required");
            }
            Secret::new(
                base.api_key
                    .as_ref()
                    .ok_or("incomplete")?
                    .expose()
                    .to_owned(),
            )
        };
        if key.is_mask() || key.expose().trim().is_empty() {
            return Err("key_required");
        }
        Ok(OcrService {
            endpoint,
            key,
            allow_internal: base.allow_internal,
        })
    }

    pub(super) fn ocr_values(
        &self,
        base: &RemoteOcr,
        mode: &str,
        mode_set: bool,
    ) -> [(&'static str, InUse); 4] {
        let field = |name, configured, environment, value| {
            let source = if configured {
                ValueSource::Configuration
            } else if environment {
                ValueSource::Environment
            } else {
                ValueSource::Default
            };
            (name, InUse { source, value })
        };
        let engine = self.text(ENGINE);
        let address = self.text(ENDPOINT);
        let selected = engine
            .clone()
            .or_else(|| base.azure.then(|| "azureai".to_owned()));
        [
            field(ENGINE, engine.is_some(), base.azure, selected.into()),
            field(MODE, self.text(MODE).is_some(), mode_set, mode.into()),
            // Do not publish the environment's private address or key.
            field(
                ENDPOINT,
                address.is_some(),
                base.endpoint.is_some(),
                address.into(),
            ),
            field(
                KEY,
                self.saved_key().is_some(),
                base.api_key.is_some(),
                Value::Null,
            ),
        ]
    }
}
