//! Two caches, shared by every account of this server. A slow or unreachable
//! page costs one request for all callers waiting at the same time.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use reqwest::Client;
use semver::Version;
use serde::Deserialize;
use tokio::time::{Instant, timeout};

use super::{Release, markup, version};
use crate::OneAtATime;
use crate::api::blocking;

const DEADLINE: Duration = Duration::from_secs(5);
const MAX_BYTES: usize = 4 * 1024 * 1024;

pub(crate) struct Releases {
    latest: Arc<Page>,
    notes: Arc<Page>,
}

impl Releases {
    pub(crate) fn new(address: Option<String>) -> Self {
        Self {
            latest: Page::new(address.clone(), What::Latest),
            notes: Page::new(address, What::Notes),
        }
    }

    pub(super) async fn latest(&self) -> Items {
        self.latest.get().await
    }

    pub(super) async fn notes(&self) -> Items {
        self.notes.get().await
    }
}

pub(super) struct Item {
    pub number: Version,
    published: Timestamp,
    pub release: Release,
}

type Items = Arc<[Item]>;

#[derive(Clone, Copy)]
enum What {
    Latest,
    Notes,
}

struct Page {
    address: Option<String>,
    what: What,
    saved: Mutex<Option<(Instant, Items)>>,
    loading: OneAtATime<Items>,
}

impl Page {
    fn new(address: Option<String>, what: What) -> Arc<Self> {
        Arc::new(Self {
            address,
            what,
            saved: Mutex::new(None),
            loading: OneAtATime::new(),
        })
    }

    async fn get(self: &Arc<Self>) -> Items {
        self.loading
            .result(|| {
                let page = Arc::clone(self);
                async move { page.read().await }
            })
            .await
    }

    async fn read(&self) -> Items {
        let Some(address) = &self.address else {
            return Items::default();
        };
        let duration = match self.what {
            What::Latest => Duration::from_mins(15),
            What::Notes => Duration::from_hours(12),
        };
        {
            let saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, items)) = &*saved
                && at.elapsed() < duration
            {
                return items.clone();
            }
        }
        let Ok(Some(items)) = timeout(DEADLINE, fetch(address, self.what)).await else {
            return Items::default();
        };
        let mut saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        *saved = Some((Instant::now(), items.clone()));
        items
    }
}

#[derive(Deserialize)]
struct Entry {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    draft: bool,
    prerelease: bool,
    body_html: Option<String>,
}

impl Entry {
    fn public(self) -> Option<Item> {
        if self.draft || self.prerelease {
            return None;
        }
        let number = version(&self.tag_name)?;
        if !number.pre.is_empty() {
            return None;
        }
        let published_at = self.published_at?;
        let published = published_at.parse().ok()?;
        let release = Release {
            html_url: format!(
                "https://github.com/stokaro/depaper/releases/tag/{}",
                self.tag_name
            ),
            name: self.name.unwrap_or_else(|| self.tag_name.clone()),
            version: self.tag_name,
            body_html: markup::safe(self.body_html.as_deref().unwrap_or_default()),
            published_at,
        };
        Some(Item {
            number,
            published,
            release,
        })
    }
}

async fn fetch(address: &str, what: What) -> Option<Items> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Depaper")
        .timeout(DEADLINE)
        .build()
        .ok()?;
    let mut left = MAX_BYTES;
    let mut all = Vec::new();
    // Bound the number of pages as well as their combined size. Never follow
    // addresses from a Link header or include a version supplied by a caller.
    for page in 1..=10 {
        let url = match what {
            What::Latest => format!("{address}/latest"),
            What::Notes => format!("{address}?per_page=100&page={page}"),
        };
        let mut response = client
            .get(url)
            .header("Accept", "application/vnd.github.html+json")
            .send()
            .await
            .ok()?;
        if response.status() != reqwest::StatusCode::OK {
            return None;
        }
        let mut data = Vec::new();
        while let Some(bytes) = response.chunk().await.ok()? {
            left = left.checked_sub(bytes.len())?;
            data.extend_from_slice(&bytes);
        }
        let (items, more) = blocking(move || decode(&data, what)).await?;
        all.extend(items);
        if !more {
            break;
        }
    }
    all.sort_by_key(|item| std::cmp::Reverse(item.published));
    Some(all.into())
}

fn decode(data: &[u8], what: What) -> Option<(Vec<Item>, bool)> {
    match what {
        What::Latest => {
            let entry = serde_json::from_slice::<Entry>(data).ok()?;
            Some((vec![entry.public()?], false))
        }
        What::Notes => {
            let entries = serde_json::from_slice::<Vec<Entry>>(data).ok()?;
            if entries.len() > 100 {
                return None;
            }
            let more = entries.len() == 100;
            Some((
                entries.into_iter().filter_map(Entry::public).collect(),
                more,
            ))
        }
    }
}
