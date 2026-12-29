//! The numbers of documents of many lists, for example of the saved views in the
//! sidebar. Only Depaper has this path.

use std::time::Duration;

use axum::Json;
use depaper_core::{Action, DocumentSelection, Error, Kind, Right};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::time::{Instant, timeout_at};

use super::selection::matching;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::texts::Text;

/// One request cannot keep the server busy for hours.
const MOST_LISTS: usize = 50;

/// The time for one request. The numbers are less important than everything else
/// that the server does.
const LONGEST: Duration = Duration::from_secs(5);

/// Nobody has to begin to count for this little time.
const TOO_SHORT: Duration = Duration::from_millis(20);

pub(super) struct CountsRequest {
    lists: Vec<Map<String, Value>>,
}

impl Input for CountsRequest {
    fn name() -> String {
        "DocumentCountsRequest".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let about = "Up to 50 lists of documents. Each one is an object with the parameters of \
                     the list, as `filters` of `selection_data/` has them. With a search, send \
                     the `ordering` of the list too.";
        let lists = fields.field("filters").required().about(about);
        Self {
            lists: lists.any_objects().unwrap_or_default(),
        }
    }
}

/// How many documents each list has, in the order of the request
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentCounts")]
pub(super) struct NumbersJson {
    /// Null if the server did not count this list: a filter is wrong, the search
    /// is not ready, or the time was over. The answer comes after about 5 seconds
    /// at the latest.
    counts: Vec<Option<u64>>,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // A user counts documents here and does not add one.
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/counts/", permission).post("counts", numbers)
}

/// The parameters that ask the index. `search::read` has their meaning.
const SEARCHES: [&str; 4] = ["text", "title_search", "query", "more_like_id"];

/// Counts one list after the other, so one request never has more than one
/// connection. The fast ones come first, and the ones with a slow filter last.
async fn numbers(call: Call, body: Body<CountsRequest>) -> Result<Json<NumbersJson>, Failure> {
    let lists = body.read(&call.request).await?.lists;
    if lists.len() > MOST_LISTS {
        let problem = Text::TooManyLists { most: MOST_LISTS };
        return Err(Failure::invalid("filters", problem));
    }
    let mut numbers = Numbers {
        call: &call,
        end: Instant::now() + LONGEST,
        counts: vec![None; lists.len()],
    };
    let has_search = |given: &Map<_, _>| SEARCHES.iter().any(|name| given.contains_key(*name));
    let (searches, others): (Vec<_>, Vec<_>) =
        (0..).zip(&lists).partition(|(_, given)| has_search(given));
    let mut slow = Vec::new();
    for (index, given) in others {
        match numbers.selection(given).await {
            Some(selection) if selection.is_slow() => slow.push((index, selection)),
            Some(selection) => numbers.count(index, &selection).await?,
            None => {}
        }
    }
    for (index, given) in searches {
        if let Some(selection) = numbers.selection(given).await {
            numbers.count(index, &selection).await?;
        }
    }
    for (index, selection) in slow {
        numbers.count(index, &selection).await?;
    }
    let counts = numbers.counts;
    Ok(Json(NumbersJson { counts }))
}

struct Numbers<'a> {
    call: &'a Call,
    /// Nothing begins after this.
    end: Instant,
    counts: Vec<Option<u64>>,
}

impl Numbers<'_> {
    /// Nothing if these filters are wrong, or if the search cannot answer now.
    /// The other lists have their numbers all the same.
    async fn selection(&self, given: &Map<String, Value>) -> Option<DocumentSelection> {
        let filters = timeout_at(self.end, matching(self.call, given)).await;
        Some(DocumentSelection::Matching {
            filters: filters.ok()?.ok()?,
            excluded: Vec::new(),
            expected_count: None,
        })
    }

    async fn count(&mut self, index: usize, selection: &DocumentSelection) -> Result<(), Failure> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left < TOO_SHORT {
            return Ok(());
        }
        let archive = &self.call.request.state.archive;
        let count = archive.count_documents(&self.call.actor, selection, left);
        self.counts[index] = match timeout_at(self.end, count).await {
            Ok(Ok(count)) => Some(count),
            Err(_) | Ok(Err(Error::TooSlow(_) | Error::Crowded | Error::Invalid(_))) => None,
            Ok(Err(error)) => return Err(error.into()),
        };
        Ok(())
    }
}
