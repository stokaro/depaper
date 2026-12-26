//! What the queue does for users: the imports, the changes of many documents,
//! and the changes of the pages of PDF files.

use depaper_database::Connection;
use depaper_tasks::{Cause, Failure, Kind, Outcome, Running, Task, Unfinished, Waiting, Work};

use crate::Imports;
use crate::document::bulk_task;
use crate::pages::{self, Assignment};

/// The work of the queue, without the regular jobs.
pub struct Works {
    imports: Imports,
    kinds: Vec<Kind>,
}

impl Works {
    pub(crate) fn new(imports: Imports) -> Self {
        let kinds = imports.kinds().iter().copied();
        let kinds = kinds.chain([Kind::BulkUpdate]).collect();
        Self { imports, kinds }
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
                None => Ok(bulk_task::run(self.imports.archive(), &task).await?),
            },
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
            Kind::BulkUpdate => Ok(true),
            _ => self.imports.counts(connection, task).await,
        }
    }

    fn clean_up(&self) {
        self.imports.clean_up();
    }
}
