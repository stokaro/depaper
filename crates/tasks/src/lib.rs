//! The queue for work in the background.
//!
//! A task is a row of the table `depaper_tasks`. [`add`] writes it in the
//! transaction of the caller, so the task exists as soon as the rest of the
//! change does, and survives the end of the server. A [`Queue`] runs the tasks
//! in their order. After the commit, [`Bell::ring`] tells the queue of this
//! process to look at once. The queues of other processes look every two
//! seconds.
//!
//! The crate knows what a task needs for its way through the queue, and nothing
//! about the work itself. That is the [`Work`] of the caller. What runs by a
//! schedule is in [`Jobs`], and the queue starts it.
//!
//! # Several processes
//!
//! Several servers can use one database. A task belongs to the process that
//! claimed it, see [`Presence`](depaper_database::Presence). When that process
//! is gone, another one closes the record, and an import starts again under a
//! new record.
//!
//! A living process can lose its connection to the database. It stops its tasks
//! then, before another one can start them again, see [`Patience`]. The result
//! must not exist twice in any case, also when a computer sleeps for an hour in
//! the middle of its work. So the work calls [`Running::succeed`] in the
//! transaction with the result. It fails when the task belongs to somebody
//! else.

mod claim;
mod error;
mod jobs;
mod keeper;
mod key;
mod names;
mod outcome;
mod pulse;
mod queue;
mod schedule;
mod task;

pub use error::Error;
pub use jobs::{Jobs, is_new_job};
pub use key::{Key, Known};
pub use names::{Kind, Status, Trigger};
pub use outcome::{Cause, Failure, Outcome, Unfinished};
pub use pulse::{Pulse, QueueState};
pub use queue::{Bell, Limits, Patience, Queue, Running, Waiting, Work};
pub use schedule::{Cron, NotASchedule, Schedule};
pub use task::{
    ATTEMPTS, Added, NewTask, Task, add, add_all, hold_private_input, private_input,
    revoke_pending, write_private_input,
};

/// Microseconds since 1970-01-01 UTC, as the database has them.
fn now() -> i64 {
    let elapsed = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    i64::try_from(elapsed.as_micros()).expect("the clock shows a year before 292000")
}
