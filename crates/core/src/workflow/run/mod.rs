//! Runs workflows: which ones an event starts, for which documents, and what they do.
//!
//! Workflows run in the order of their number, and with the same number the oldest one
//! first. Each one sees what the ones before it have changed.

mod engine;
mod filters;
mod subject;
mod traces;
mod updates;

pub(crate) use engine::{ACTIONS, EVENTS, Event, Fitting, LeftOut, Outcome, Workflows};
pub(crate) use filters::{Arrival, Source};
pub(crate) use subject::Subject;
pub(crate) use traces::{Reported, store};
pub use updates::WorkflowRuns;
pub(crate) use updates::{last_text, start_later};
