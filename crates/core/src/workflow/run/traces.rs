//! What is left of the runs of workflows: rows in the database, and lines in the log.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, escaped};

use super::{Event, LeftOut};
use crate::{Error, Kind, now};

/// Notes that these workflows ran for a document. A workflow that is gone since then is left
/// out.
pub(crate) async fn store(
    connection: &mut Connection,
    document: i64,
    runs: &[(i64, Event)],
) -> Result<(), Error> {
    for (workflow, event) in runs {
        let id = || Expr::col(Alias::new("id"));
        let row = Query::select()
            .expr(id())
            .expr(Expr::val(document))
            .expr(Expr::val(*event as i32))
            .expr(Expr::val(now()))
            .from(Alias::new(Kind::Workflow.place().table))
            .and_where(id().eq(*workflow))
            .take();
        let insert = Query::insert()
            .into_table(Alias::new("depaper_workflow_runs"))
            .columns(["workflow_id", "document_id", "trigger_kind", "run_at"].map(Alias::new))
            .select_from(row)
            .expect("both have four columns")
            .take();
        connection.execute(&insert).await?;
    }
    Ok(())
}

/// The actions that the log has named since the start of the server. Clones share it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Reported(Arc<Mutex<BTreeSet<LeftOut>>>);

impl Reported {
    /// Names each skipped action once with the reason. A workflow can run
    /// for thousands of documents.
    pub fn report(&self, left_out: Vec<LeftOut>) {
        for action in left_out {
            let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if known.contains(&action) {
                continue;
            }
            let rest = match action.keeps_document {
                true => "the document does not go to the trash either, and the other actions run",
                false => "its other actions run",
            };
            let name = escaped(&action.name);
            if let Some(remedy) = action.remedy {
                tracing::error!(
                    workflow = action.workflow,
                    "the workflow {name} should {}. {remedy}. As a result, {rest}",
                    action.action,
                );
            } else {
                tracing::warn!(
                    workflow = action.workflow,
                    "the workflow {name} should {}, and Depaper cannot do this yet. {rest}",
                    action.action,
                );
            }
            known.insert(action);
        }
    }
}
