//! Runs one workflow for the documents that a user names.

use depaper_database::Connection;
use depaper_tasks::{Failure, Outcome, Running};
use depaper_texts::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::stored::Cause;
use super::{Event, StoredRuns, Workflows};
use crate::access::not_allowed;
use crate::object::{one, plain, visible};
use crate::{Access, Action, Actor, Error, Imports, Kind, Problems, Right, Workflow, reasons};

/// The name of the field in the API.
const FIELD: &str = "non_field_errors";

/// How many documents a failure names.
const MOST_NAMED: usize = 20;

/// How often a run begins again because somebody has changed the document meanwhile.
const TRIES: usize = 10;

/// What a user has asked for, in the record of the task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ByHand {
    pub workflow: i64,
    /// Otherwise it runs for all documents, whatever its triggers say.
    pub uses_filters: bool,
}

/// The end of the run for one document.
enum End {
    Ran,
    /// The filters are for others.
    LeftOut,
    Unavailable,
    Stopped,
    Unanswered,
}

/// The user who has started the run, and one of the documents.
struct ByUser<'a> {
    workflows: &'a Workflows,
    task: &'a Running,
    user: i64,
    document: i64,
}

#[derive(Default)]
struct Numbers {
    ran: usize,
    left_out: usize,
    failed: Vec<i64>,
}

impl ByHand {
    /// Whether the user can start this workflow for these documents. The workflow can give a
    /// document to somebody else, so the user needs the right to do that.
    pub async fn check(
        self,
        connection: &mut Connection,
        actor: &Actor,
        documents: &[i64],
    ) -> Result<(), Error> {
        actor.require(Right::To(Action::View, Kind::Workflow))?;
        actor
            .require_all(connection, Access::Share, Kind::Document, documents)
            .await?;
        let reading = plain::<Workflow>(actor);
        let known = one(
            connection,
            &reading,
            self.workflow,
            visible::<Workflow>(actor),
        )
        .await;
        let problem = match known {
            Ok(found)
                if found.object.is_enabled
                    && found
                        .object
                        .triggers
                        .iter()
                        .any(|trigger| trigger.kind == Event::ByHand as i32) =>
            {
                return Ok(());
            }
            Ok(_) => Text::WorkflowNotByHand,
            Err(Error::NotFound) => Text::MissingObject {
                kind: Kind::Workflow.code(),
                id: self.workflow,
            },
            Err(error) => return Err(error),
        };
        Err(Problems::one(FIELD, problem).into())
    }

    /// Runs the workflow for one document after the other. A document with a problem does not
    /// stop the others.
    pub async fn run(
        self,
        imports: &Imports,
        task: &Running,
        user: i64,
        documents: &[i64],
    ) -> Result<Outcome, Failure> {
        let runs = StoredRuns(imports.clone());
        let mut numbers = Numbers::default();
        for document in documents {
            // Retry known transaction conflicts in StoredRuns. Never replay a document
            // when the connection was lost and the commit may have succeeded.
            match self.run_for(&runs, task, user, *document).await {
                Ok(End::Ran) => numbers.ran += 1,
                Ok(End::LeftOut) => numbers.left_out += 1,
                Ok(End::Unanswered) => numbers.failed.push(*document),
                Ok(End::Stopped) => {
                    let words = numbers.in_words(documents.len());
                    return Err(
                        Failure::new("Stopped", format!("The run was stopped. {words}"))
                            .with("failed", numbers.failures()),
                    );
                }
                // Nobody can start it any more, so the next documents have the same answer.
                Ok(End::Unavailable) => {
                    let words = numbers.in_words(documents.len());
                    let message =
                        format!("Somebody has turned the workflow off or deleted it. {words}");
                    return Err(
                        Failure::new("InvalidInput", message).with("failed", numbers.failures())
                    );
                }
                Err(error) => {
                    tracing::error!(
                        document,
                        workflow = self.workflow,
                        "a workflow does not run for a document: {}",
                        reasons(&error)
                    );
                    if error.concerns_all() {
                        let words = numbers.in_words(documents.len());
                        let message = format!(
                            "The result for document {document} is uncertain. Check it before starting again. The server log has the reason. {words}"
                        );
                        let mut failed = numbers.failures();
                        failed.push(json!({ "document_id": document, "reason": "uncertain" }));
                        return Err(
                            Failure::new("InstallationError", message).with("failed", failed)
                        );
                    }
                    numbers.failed.push(*document);
                }
            }
        }
        if numbers.failed.is_empty() {
            let count = |number: usize| u64::try_from(number).unwrap_or(u64::MAX);
            return Ok(Outcome::default()
                .with("failed", numbers.failures())
                .with("workflow_runs", count(numbers.ran))
                .with("filtered_out", count(numbers.left_out)));
        }
        Err(
            Failure::new("WorkflowError", numbers.in_words(documents.len()))
                .with("failed", numbers.failures()),
        )
    }

    async fn run_for(
        self,
        runs: &StoredRuns,
        task: &Running,
        user: i64,
        id: i64,
    ) -> Result<End, Error> {
        let archive = runs.0.archive();
        let mut tries = 0;
        loop {
            tries += 1;
            let workflows = Workflows::read_one(archive, self.workflow, self.uses_filters).await?;
            if workflows.is_empty() {
                return Ok(End::Unavailable);
            }
            let by_user = ByUser {
                task,
                user,
                document: id,
                workflows: &workflows,
            };
            {
                let mut connection = archive.database().connection().await?;
                if !task.is_ours(&mut connection).await? {
                    return Ok(End::Stopped);
                }
                by_user.authorize(&mut connection).await?;
            }
            let result = tokio::select! {
                biased;
                () = task.stopped() => return Ok(End::Stopped),
                result = runs.run(&workflows, id) => result?,
            };
            let Some(changed) = result.changed else {
                return Ok(if result.unanswered {
                    End::Unanswered
                } else {
                    End::LeftOut
                });
            };
            match runs.write(&changed, &by_user).await {
                Err(Error::ChangedMeanwhile) if tries < TRIES => {}
                written => return written.map(|()| End::Ran),
            }
        }
    }
}

impl Cause for ByUser<'_> {
    const EVENT: Event = Event::ByHand;

    /// The rights can be others than at the request.
    async fn holds(&self, connection: &mut Connection) -> Result<bool, Error> {
        if !self.task.hold_for_step(connection).await? {
            return Ok(false);
        }
        self.authorize(connection).await?;
        self.workflows.still_enabled(connection).await
    }
}

impl ByUser<'_> {
    async fn authorize(&self, connection: &mut Connection) -> Result<(), Error> {
        let actor = Actor::of_user(connection, self.user).await?;
        let actor = actor.ok_or_else(not_allowed)?;
        actor.require(Right::To(Action::View, Kind::Workflow))?;
        let documents = [self.document];
        actor
            .require_all(connection, Access::Share, Kind::Document, &documents)
            .await?;
        Ok(())
    }
}

impl Numbers {
    fn failures(&self) -> Vec<Value> {
        self.failed
            .iter()
            .map(|id| json!({ "document_id": id, "reason": "workflow_failed" }))
            .collect()
    }

    /// For the user, who has named the documents.
    fn in_words(&self, all: usize) -> String {
        let Self {
            ran,
            left_out,
            failed,
        } = self;
        let mut words = format!(
            "The workflow ran for {ran} of {all} documents. Its filters left out {left_out}."
        );
        if !failed.is_empty() {
            let named: Vec<_> = failed.iter().take(MOST_NAMED).map(i64::to_string).collect();
            let more = if failed.len() > MOST_NAMED {
                ", ..."
            } else {
                ""
            };
            words += &format!(
                " It did not work for {}: {}{more}. The log of the server has the reasons.",
                failed.len(),
                named.join(", ")
            );
        }
        words
    }
}
