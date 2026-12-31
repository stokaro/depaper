//! What the queue does for users: the imports, the changes of many documents, the
//! changes of the pages of PDF files, new readings of documents, and the ZIP files of
//! share links.

use depaper_database::Connection;
use depaper_tasks::{Cause, Failure, Kind, Outcome, Running, Task, Unfinished, Waiting, Work};

use crate::bundle::packing;
use crate::document::bulk_task;
use crate::pages::{self, Assignment};
use crate::{Imports, Renewals, renewal, trash};

/// The work of the queue, without the regular jobs.
pub struct Works {
    imports: Imports,
    renewals: Renewals,
    kinds: Vec<Kind>,
}

impl Works {
    pub(crate) fn new(imports: Imports) -> Self {
        let kinds = imports.kinds().iter().copied();
        let others = [
            Kind::BulkUpdate,
            Kind::BulkDelete,
            Kind::BulkRestore,
            Kind::ReprocessDocument,
            Kind::BuildShareLink,
            Kind::ApplyAiSuggestions,
        ];
        let kinds = kinds.chain(others).collect();
        let renewals = Renewals::new(imports.clone());
        Self {
            imports,
            renewals,
            kinds,
        }
    }
}

impl Work for Works {
    fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    async fn run(&self, task: Running) -> Result<Outcome, Unfinished> {
        match task.kind {
            Kind::BulkUpdate => match Assignment::of(&task) {
                Some(assignment) => Ok(pages::run(&self.imports, &task, &assignment).await?),
                None => Ok(bulk_task::run(&self.imports, &task).await?),
            },
            Kind::BulkDelete => Ok(bulk_task::run(&self.imports, &task).await?),
            Kind::BulkRestore => Ok(trash::task::run(self.imports.archive(), &task).await?),
            Kind::ReprocessDocument => renewal::run(&self.renewals, task).await,
            Kind::BuildShareLink => packing::run(&self.imports, task).await,
            Kind::ApplyAiSuggestions => {
                crate::configuration::automation::run(&self.imports, task).await
            }
            _ => self.imports.run(task).await,
        }
    }

    fn waiting(&self) -> Waiting {
        self.imports.waiting()
    }

    fn explain(&self, task: &Task, cause: Cause) -> Failure {
        match task.kind {
            Kind::BulkUpdate => match Assignment::of(task) {
                Some(assignment) => pages::explain(task, &assignment, cause),
                None => bulk_task::explain(task, cause),
            },
            Kind::BulkDelete => bulk_task::explain(task, cause),
            Kind::BulkRestore => trash::task::explain(task, cause),
            Kind::ReprocessDocument => renewal::explain(task, cause),
            Kind::BuildShareLink => packing::explain(task, cause),
            Kind::ApplyAiSuggestions => {
                Failure::new(cause.error_type(), "Automatic suggestions stopped.")
            }
            _ => self.imports.explain(task, cause),
        }
    }

    async fn failed(
        &self,
        connection: &mut Connection,
        task: &Task,
        words: &str,
        was_interrupted: bool,
    ) -> Result<(), depaper_database::Error> {
        match task.kind {
            Kind::BulkUpdate => match Assignment::of(task) {
                Some(assignment) => pages::failed(connection, task, &assignment, words).await,
                None => bulk_task::failed(connection, task, words).await,
            },
            Kind::BulkDelete => bulk_task::failed(connection, task, words).await,
            Kind::BuildShareLink => packing::failed(connection, task, words).await,
            // Nobody waits for the end of a single reading.
            Kind::BulkRestore | Kind::ReprocessDocument | Kind::ApplyAiSuggestions => Ok(()),
            _ => {
                let imports = &self.imports;
                imports
                    .failed(connection, task, words, was_interrupted)
                    .await
            }
        }
    }

    async fn counts(
        &self,
        connection: &mut Connection,
        task: &Task,
    ) -> Result<bool, depaper_database::Error> {
        match task.kind {
            Kind::BulkUpdate
            | Kind::BulkDelete
            | Kind::BulkRestore
            | Kind::BuildShareLink
            | Kind::ApplyAiSuggestions => Ok(true),
            Kind::ReprocessDocument => Ok(renewal::counts(task)),
            _ => self.imports.counts(connection, task).await,
        }
    }

    fn clean_up(&self) {
        self.imports.clean_up();
    }
}
