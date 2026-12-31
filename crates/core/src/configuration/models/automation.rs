//! Automatic suggestions have their own local approval. A database row only
//! identifies the rule that was reviewed. It cannot grant access to a model.

mod apply;
mod task;
pub(crate) use task::run;

use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_tasks::{Kind, NewTask, Trigger};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AiError, Archive, Error, Models, Purpose, Service};
use crate::{Workflow, WorkflowAction};

struct Permission<'a> {
    models: &'a Models,
    service: Service,
    target: &'a str,
    entries: &'a str,
    uuid: String,
    takeover: Option<i64>,
}

impl<'a> Permission<'a> {
    async fn read(archive: &'a Archive) -> Result<Self, AiError> {
        let models = archive.workflow_models.as_ref().ok_or(AiError::Disabled)?;
        let (target, entries) = models
            .local
            .workflow_approval
            .as_deref()
            .and_then(|value| value.rsplit_once(' '))
            .ok_or(AiError::Disabled)?;
        // Use the ordinary language service checks with just this grant. The
        // manual endpoint's approval never authorizes background requests.
        let mut local = models.local.clone();
        local.approval = Some(target.to_owned());
        let saved = archive.saved_configuration().await?;
        let service = Service::read(&saved, archive, &local, Purpose::Language)?;
        let installation = Query::select()
            .columns(["uuid", "takeover_finished_at"].map(Alias::new))
            .from(Alias::new("depaper_installation"))
            .take();
        let mut connection = archive.database().connection().await.map_err(Error::from)?;
        let (uuid, takeover): (String, Option<i64>) = connection
            .fetch_one(&installation)
            .await
            .map_err(Error::from)?;
        Ok(Self {
            models,
            service,
            target,
            entries,
            uuid,
            takeover,
        })
    }

    // Do this after acquiring the document and workflow locks. Permission
    // can change while waiting even after the response passed its checks.
    async fn still_active(
        &self,
        archive: &Archive,
        connection: &mut Connection,
    ) -> Result<(), Error> {
        let mut local = self.models.local.clone();
        local.approval = Some(self.target.to_owned());
        let saved = crate::configuration::saved_on(connection).await?;
        let current = Service::read(&saved, archive, &local, Purpose::Language);
        if !current.is_ok_and(|service| service == self.service) {
            return Err(Error::ChangedMeanwhile);
        }
        Ok(())
    }

    fn marker(&self, id: i64, revision: Option<&str>) -> Option<String> {
        let expected =
            Models::workflow_receipt(self.target, &self.uuid, self.takeover, id, revision);
        self.entries
            .split(',')
            .any(|entry| entry == expected)
            .then_some(expected)
    }
}

impl Archive {
    /// An editor can show which workflows have local permission to use a model.
    /// Never expose the destination or the approval string to the browser.
    pub async fn approved_workflows(&self, actor: &crate::Actor) -> Result<Vec<i64>, Error> {
        use crate::{Action, Kind, Right};
        use depaper_database::sea_query::Order;
        if !actor.may(Right::To(Action::View, Kind::Workflow)) {
            return Ok(Vec::new());
        }
        let grant = match Permission::read(self).await {
            Ok(grant) => grant,
            Err(AiError::Archive(error)) => return Err(error),
            Err(_) => return Ok(Vec::new()),
        };
        let actions = Query::select()
            .column(Alias::new("workflow_id"))
            .from(Alias::new(Kind::WorkflowAction.place().table))
            .and_where(Expr::col(Alias::new("kind")).eq(8))
            .take();
        let rules = Query::select()
            .columns(["id", "ai_revision"].map(Alias::new))
            .from(Alias::new(Kind::Workflow.place().table))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .and_where(Expr::col(Alias::new("id")).in_subquery(actions))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.database().connection().await?;
        let rows: Vec<(i64, Option<String>)> = connection.fetch_all(&rules).await?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, revision)| grant.marker(id, revision.as_deref()).map(|_| id))
            .collect())
    }
}

/// A missing or invalid grant affects just this action. Mail and assignments
/// in the same workflow must still run.
pub(crate) async fn confirmed(archive: &Archive, rules: &[Workflow]) -> BTreeMap<i64, String> {
    if !rules.iter().any(|w| w.actions.iter().any(|a| a.kind == 8)) {
        return BTreeMap::new();
    }
    let Ok(grant) = Permission::read(archive).await else {
        tracing::error!(
            "Automatic suggestions are off or unconfirmed. Review AI settings with depaper check --ai."
        );
        return BTreeMap::new();
    };
    rules
        .iter()
        .filter_map(|rule| {
            grant
                .marker(rule.id, rule.ai_revision.as_deref())
                .map(|stamp| (rule.id, stamp))
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Request {
    workflow: i64,
    action: i64,
    marker: String,
}

impl Request {
    pub(crate) fn new(
        approved: &BTreeMap<i64, String>,
        workflow: i64,
        action: &WorkflowAction,
    ) -> Option<Self> {
        WorkflowAction::suggested_names(&action.suggestion_fields())?;
        Some(Self {
            workflow,
            action: action.id,
            marker: approved.get(&workflow)?.clone(),
        })
    }
}

/// Only finish a deferred move if the rule that requested it still exists
/// in the same version. It can be a later rule than the one asking for AI.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Trash {
    workflow: i64,
    revision: Option<String>,
}

impl Trash {
    pub(crate) fn for_rule(rule: &Workflow) -> Self {
        Self {
            workflow: rule.id,
            revision: rule.ai_revision.clone(),
        }
    }

    async fn check(&self, connection: &mut Connection) -> Result<(), Error> {
        let query = Query::select()
            .column(Alias::new("ai_revision"))
            .from(Alias::new("depaper_workflows"))
            .and_where(Expr::col(Alias::new("id")).eq(self.workflow))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .take();
        let latest = connection
            .fetch_optional::<(Option<String>,)>(&query)
            .await?;
        if latest.as_ref().map(|(value,)| value) != Some(&self.revision) {
            return Err(Error::ChangedMeanwhile);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Pending {
    request: Request,
    file: i64,
    owner: Option<i64>,
    modified: i64,
    previous: Option<String>,
    last: bool,
    trash: Option<Trash>,
}

impl Pending {
    /// An earlier action can have changed the title or tags. For a deferred
    /// move, all previous actions must have succeeded on this very document.
    async fn check_document(&self, connection: &mut Connection, id: i64) -> Result<(), Error> {
        let mut expected = self.modified;
        if let Some(task) = &self.previous {
            let previous = Query::select()
                .column(Alias::new("result"))
                .from(Alias::new("depaper_tasks"))
                .and_where(Expr::col(Alias::new("kind")).eq(Kind::ApplyAiSuggestions.name()))
                .and_where(Expr::col(Alias::new("task_id")).eq(task.as_str()))
                .and_where(Expr::col(Alias::new("status")).eq("success"))
                .take();
            let stamp = connection
                .fetch_optional::<(Option<String>,)>(&previous)
                .await?
                .and_then(|(raw,)| raw)
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .and_then(|v| v["modified_at"].as_i64());
            if let Some(at) = stamp {
                expected = at;
            } else if self.trash.is_some() {
                return Err(Error::ChangedMeanwhile);
            }
        }
        if crate::document::modified_at(connection, id).await? != Some(expected)
            && !crate::moves::is_only_moved(connection, id, expected).await?
        {
            return Err(Error::ChangedMeanwhile);
        }
        if let Some(trash) = &self.trash {
            trash.check(connection).await?;
        }
        Ok(())
    }
}

/// Return whether the workflow has more work. A document without text
/// needs no model call and can finish the remaining actions now.
pub(crate) async fn enqueue(
    connection: &mut Connection,
    document: i64,
    requests: &[Request],
    trash: Option<&Trash>,
) -> Result<bool, Error> {
    if requests.is_empty() {
        return Ok(false);
    }
    let query = Query::select()
        .columns(["owner_id", "current_file_id"].map(Alias::new))
        .from(Alias::new("depaper_documents"))
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .and_where(Expr::col(Alias::new("deleted_at")).is_null())
        .take();
    let Some((owner, file)) = connection
        .fetch_optional::<(Option<i64>, i64)>(&query)
        .await?
    else {
        return Ok(false);
    };
    let text =
        crate::document::parts::texts(connection, crate::document::Text::Beginning(4000), &[file])
            .await?;
    if text.get(&file).is_none_or(|v| v.trim().is_empty()) {
        return Ok(false);
    }
    let modified = crate::document::modified_at(connection, document)
        .await?
        .ok_or(Error::NotFound)?;
    let mut previous = None;
    for (index, request) in requests.iter().enumerate() {
        let pending = Pending {
            request: request.clone(),
            owner,
            file,
            modified,
            previous,
            last: index + 1 == requests.len(),
            trash: trash.cloned(),
        };
        let task = NewTask {
            kind: Kind::ApplyAiSuggestions,
            trigger: Trigger::System,
            owner,
            input: [("document_id".into(), Value::from(document))]
                .into_iter()
                .collect(),
            private_input: Some(
                serde_json::to_string(&pending)
                    .expect("a suggestion task contains only IDs, versions and its marker"),
            ),
        };
        previous = Some(depaper_tasks::add(connection, &task).await?.task_id);
    }
    Ok(true)
}
