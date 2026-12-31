//! Runs workflows: which ones an event starts, for which documents, and what they do.
//!
//! Workflows run in the order of their number, and with the same number the oldest one
//! first. Each one sees what the ones before it have changed.

mod by_hand;
mod delivery;
mod engine;
mod filters;
mod schedule;
mod stored;
mod subject;
mod traces;
mod updates;
mod webhook;

pub(crate) use by_hand::ByHand;
pub(crate) use delivery::{Prepared, enqueue};
pub(crate) use engine::{ACTIONS, EVENTS, Event, Fitting, LeftOut, Outcome, Workflows};
pub(crate) use filters::{Arrival, Source};
pub use schedule::ScheduledRuns;
pub(crate) use stored::{StoredRuns, last_text};
pub(crate) use subject::Subject;
pub(crate) use traces::{Reported, store};
pub use updates::WorkflowRuns;
pub(crate) use updates::start_later;
pub use webhook::{WebhookContent, WebhookRequest, WebhookResult, WebhookSender};
