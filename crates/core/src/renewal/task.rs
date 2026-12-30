//! One reading as a task of the queue.

use std::pin::pin;

use depaper_database::Connection;
use depaper_processing::Stop;
use depaper_tasks::{
    ATTEMPTS, Cause, Failure, Kind, NewTask, Outcome, Running, Task, Trigger, Unfinished,
    write_private_input,
};
use serde::{Deserialize, Serialize};
use serde_json::Map;

use super::{Caller, Renewals, Trouble, WhatAgain, failure};
use crate::Error;

/// The part of the record that no client sees.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    document: i64,
    /// The queue can transfer an orphaned task to an administrator.
    /// A task saved before we recorded the requester stays local.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    requester: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    remote_ocr: bool,
    /// The last attempt that has read the original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read_by: Option<i32>,
}

impl Assignment {
    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("it is JSON")
    }
}

fn assignment(task: &Task) -> Option<Assignment> {
    serde_json::from_str(task.private_input.as_deref()?).ok()
}

pub(super) fn remote_request(task: &Task) -> Option<(i64, bool)> {
    let job = assignment(task)?;
    Some((job.requester?, job.remote_ocr))
}

/// A reading that the user who requested it can take back while it waits.
pub(crate) fn new_task(document: i64, user: i64, parent: &str, remote_ocr: bool) -> NewTask {
    let assignment = Assignment {
        document,
        requester: Some(user),
        remote_ocr,
        read_by: None,
    };
    NewTask {
        kind: Kind::ReprocessDocument,
        trigger: Trigger::Manual,
        owner: Some(user),
        input: Map::from_iter([("parent_task_id".to_owned(), parent.into())]),
        private_input: Some(assignment.to_json()),
    }
}

/// Notes that this attempt has a copy of the original, and that the engines read it now.
pub(super) async fn note_copy(
    connection: &mut Connection,
    task: &Running,
    document: i64,
) -> Result<(), Error> {
    let mut assignment = assignment(task).expect("the running task has a checked assignment");
    debug_assert_eq!(assignment.document, document);
    assignment.read_by = Some(task.attempt);
    Ok(write_private_input(connection, task.id, Some(&assignment.to_json())).await?)
}

/// Whether an attempt counts that ended with the server. Only the engines can end it. A
/// person stops the server when the disk with the originals does not answer, and the
/// document is not the reason.
pub(crate) fn counts(task: &Task) -> bool {
    assignment(task).is_none_or(|assignment| assignment.read_by == Some(task.attempt))
}

/// The success is in the transaction with the change already. If the server stops, the
/// task waits for the next one, and this attempt does not count: the document is not
/// the reason. If the time is over, the queue has written that already.
pub(crate) async fn run(renewals: &Renewals, task: Running) -> Result<Outcome, Unfinished> {
    let Some(Assignment {
        document,
        requester,
        remote_ocr,
        ..
    }) = assignment(&task)
    else {
        return Err(Failure::new(
            "InvalidInput",
            "The document stays as it was. This version of Depaper cannot read the task, perhaps \
             because another version has written it. Start the operation again.",
        )
        .into());
    };
    if remote_ocr && requester.is_none() {
        tracing::warn!(
            document,
            "reading locally because the original requester was not recorded"
        );
    }
    let stop = Stop::new();
    let caller = Caller::Task(&task, &stop);
    let mut work = pin!(renewals.renew(caller, document, WhatAgain::Everything));
    let result = tokio::select! {
        result = &mut work => result,
        () = task.stopped() => {
            stop.stop();
            work.await
        }
    };
    result.map_err(|trouble| match trouble {
        Trouble::Stopped => Unfinished::Waits,
        trouble => failure(document, trouble).into(),
    })
}

/// The words when the queue ends the task.
pub(crate) fn explain(task: &Task, cause: Cause) -> Failure {
    let message = match cause {
        cause if cause.is_interruption() && task.starts_again() => cause.message(task),
        Cause::ServerEnded | Cause::DatabaseLost => format!(
            "The document stays as it was. The server ended {ATTEMPTS} times while it read the \
             document, so it does not start again. Perhaps the file is the reason."
        ),
        Cause::TimeLimit(_) => format!(
            "The document stays as it was. {} A file with very many pages can need more time, and \
             so can a media folder that does not answer.",
            cause.message(task)
        ),
        Cause::Defect => cause.message(task),
    };
    let failure = Failure::new(cause.error_type(), message);
    match assignment(task) {
        Some(Assignment { document, .. }) => failure.with("document_id", document),
        None => failure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_preserves_the_request_and_old_jobs_stay_local() {
        let old = r#"{"document":37,"read_by":2}"#;
        let earlier: Assignment = serde_json::from_str(old).unwrap();
        assert!(!earlier.remote_ocr);
        assert_eq!(earlier.requester, None);
        assert_eq!(earlier.to_json(), old);
        for requested in [false, true] {
            let job = new_task(37, 1, "parent", requested);
            assert!(!job.input.contains_key("remote_ocr"));
            let input = job.private_input.unwrap();
            let mut work: Assignment = serde_json::from_str(&input).unwrap();
            assert_eq!(work.remote_ocr, requested);
            work.read_by = Some(2);
            let restarted: Assignment = serde_json::from_str(&work.to_json()).unwrap();
            assert_eq!(restarted, work);
            assert_eq!(restarted.requester, Some(1));
        }
    }
}
