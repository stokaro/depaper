//! A restore that belongs to the archive after the request returns.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, ExprTrait, Query};
use depaper_tasks::{
    Added, Cause, Failure, Kind as TaskKind, NewTask, Outcome, Running, Status, Task, Trigger, add,
};
use depaper_texts::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Trash, entries, restore};
use crate::access::not_allowed;
use crate::document::bulk_task::{TRIES, has_succeeded, of_database};
use crate::label::lock_these;
use crate::persistence::{GaveUp, persist};
use crate::{Action, Actor, Archive, Error, Kind, Right, reasons};

const DELETE: Right = Right::To(Action::Delete, Kind::Document);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    user: i64,
    /// A later deletion of the same entry does not belong to this request.
    deleted_at: BTreeMap<i64, Option<i64>>,
}

impl Trash {
    /// Records a restore before the client can leave. Checks the rights now and
    /// again when the task runs.
    pub async fn start_restore(&self, actor: &Actor, ids: &[i64]) -> Result<Added, Error> {
        actor.require(DELETE)?;
        let user = actor.user_id().ok_or_else(not_allowed)?;
        let archive = &self.0.archive;
        let mut connection = archive.database().connection().await?;
        let entries = entries::still_there(&mut connection, actor, ids, None).await?;
        let mut deleted_at: BTreeMap<_, _> = ids.iter().map(|&id| (id, None)).collect();
        for entry in entries {
            deleted_at.insert(entry.id, Some(entry.deleted_at));
        }
        let input = Map::from_iter([("document_count".into(), json!(deleted_at.len()))]);
        let assignment = Assignment { user, deleted_at };
        let task = NewTask {
            kind: TaskKind::BulkRestore,
            trigger: Trigger::Manual,
            owner: Some(user),
            input,
            private_input: Some(serde_json::to_string(&assignment).expect("an assignment is JSON")),
        };
        let added = add(&mut connection, &task).await?;
        archive.task_bell().ring();
        Ok(added)
    }

    /// The requester can see the outcome even if their account does not have
    /// access to the task list or loses the right to restore documents.
    pub async fn restore_status(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<(Status, Map<String, Value>), Error> {
        let owner = actor.user_id().ok_or_else(not_allowed)?;
        let mut connection = self.0.archive.database().connection().await?;
        let column = |name| Kind::Task.column(name);
        let query = Query::select()
            .columns(["status", "result"].map(Alias::new))
            .from(Alias::new(Kind::Task.place().table))
            .and_where(column("id").eq(id))
            .and_where(column("owner_id").eq(owner))
            .and_where(column("kind").eq(TaskKind::BulkRestore.name()))
            .take();
        let Some((status, result)): Option<(String, Option<String>)> =
            connection.fetch_optional(&query).await?
        else {
            return Err(Error::NotFound);
        };
        let status = Status::from_name(&status).ok_or(Error::NotFound)?;
        let result = result
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Ok((status, result))
    }
}

pub(crate) async fn run(archive: &Archive, task: &Running) -> Result<Outcome, Failure> {
    let Some(assignment): Option<Assignment> = task
        .private_input
        .as_deref()
        .and_then(|input| serde_json::from_str(input).ok())
    else {
        return Err(Failure::new(
            "InvalidInput",
            "The restore request could not be read. Nothing was restored.",
        ));
    };
    let known: Vec<_> = assignment
        .deleted_at
        .iter()
        .filter_map(|(&id, deleted)| deleted.map(|_| id))
        .collect();
    let attempt = || async {
        let mut transaction = archive.database().begin().await?;
        if !task.is_ours(&mut transaction).await? {
            return Ok(None);
        }
        let actor = Actor::of_user(&mut transaction, assignment.user)
            .await?
            .ok_or_else(not_allowed)?;
        actor.require(DELETE)?;
        let roots = entries::documents_of(&mut transaction, &known).await?;
        lock_these(&mut transaction, &roots).await?;
        let mut entries = entries::restorable(&mut transaction, &actor, &known).await?;
        entries.retain(|entry| assignment.deleted_at[&entry.id] == Some(entry.deleted_at));
        let restored: BTreeSet<_> = entries.iter().map(|entry| entry.id).collect();
        let left_out: Vec<_> = assignment
            .deleted_at
            .keys()
            .filter(|id| !restored.contains(id))
            .map(|id| json!({"id": id, "reason": "no_longer_in_trash"}))
            .collect();
        let outcome = Outcome::default()
            .with("document_count", restored.len())
            .with("left_out", left_out);
        restore(&mut transaction, &entries).await?;
        match task.succeed(&mut transaction, &outcome).await {
            Ok(()) => transaction.commit().await?,
            Err(depaper_tasks::Error::Lost) => return Ok(None),
            Err(depaper_tasks::Error::Database(error)) => return Err(error.into()),
        }
        Ok(Some(outcome))
    };
    match persist(archive, task, "restore", TRIES, attempt).await {
        Ok(Some(outcome)) => {
            archive.ring();
            archive.follow_names_later();
            Ok(outcome)
        }
        Ok(None) if has_succeeded(archive, task).await => {
            archive.follow_names_later();
            Ok(Outcome::default())
        }
        Ok(None) | Err(GaveUp::Stopped) => Err(Failure::new(
            "Stopped",
            "The operation stopped. Nothing was restored.",
        )),
        Err(GaveUp::Failed(Error::Forbidden(text))) => Err(Failure::new(
            "PermissionDenied",
            format!(
                "Nothing was restored. {}",
                Language::english().plain_text(&text)
            ),
        )),
        Err(GaveUp::Failed(error)) => {
            tracing::error!("cannot restore from the trash: {}", reasons(&error));
            Err(of_database(&error))
        }
    }
}

pub(crate) fn explain(task: &Task, cause: Cause) -> Failure {
    Failure::new(
        cause.error_type(),
        format!("{} Nothing was restored.", cause.message(task)),
    )
}
