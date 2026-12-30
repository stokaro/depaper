//! The workflow fixes the content here. The server checks the destination
//! again before it opens a connection. A queued request contains secrets.

use std::collections::BTreeMap;
use std::fmt::Debug;

use depaper_mail::Attachment;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

/// One rendered request. Keep header values and the body out of logs.
#[derive(Clone, Serialize, Deserialize)]
pub struct WebhookRequest {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub content: WebhookContent,
    pub as_json: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum WebhookContent {
    Fields(BTreeMap<String, String>),
    Text(String),
}

pub enum WebhookResult {
    Delivered,
    Rejected,
    NoDelivery,
}

pub trait WebhookSender: Debug + Send + Sync {
    /// Check the scheme and port without looking up the host.
    fn accepts(&self, address: &str) -> bool;

    /// A receiver may reject a request temporarily. A failure to reach a
    /// receiver must not result in a second request.
    fn send(
        &self,
        request: WebhookRequest,
        file: Option<Attachment>,
    ) -> BoxFuture<'_, WebhookResult>;
}
