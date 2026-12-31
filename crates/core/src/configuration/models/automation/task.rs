//! Run one action. No model connection holds a database transaction.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_tasks::{Failure, Outcome, Running, Unfinished};
use serde_json::Value;

use super::super::{Question, Suggestions, answer, question};
use super::{AiError, Archive, Error, Pending, Permission, apply};
use crate::{Actor, Imports, WorkflowAction};

#[derive(PartialEq)]
pub(super) struct Rule {
    pub fields: Vec<String>,
    pub create: bool,
    pub replace: bool,
}

impl Pending {
    pub(super) async fn rule(
        &self,
        connection: &mut Connection,
        grant: &Permission<'_>,
        id: i64,
    ) -> Result<Rule, Error> {
        self.check_document(connection, id).await?;
        let request = &self.request;
        let version = Query::select()
            .column(Alias::new("ai_revision"))
            .from(Alias::new("depaper_workflows"))
            .and_where(Expr::col(Alias::new("id")).eq(request.workflow))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .take();
        let marker = connection
            .fetch_optional::<(Option<String>,)>(&version)
            .await?
            .and_then(|(revision,)| grant.marker(request.workflow, revision.as_deref()));
        if marker.as_deref() != Some(&request.marker) {
            return Err(Error::ChangedMeanwhile);
        }
        let action = Query::select()
            .columns(
                [
                    "ai_suggestion_fields",
                    "ai_create_missing",
                    "ai_overwrite_existing",
                ]
                .map(Alias::new),
            )
            .from(Alias::new("depaper_workflow_actions"))
            .and_where(Expr::col(Alias::new("id")).eq(request.action))
            .and_where(Expr::col(Alias::new("workflow_id")).eq(request.workflow))
            .and_where(Expr::col(Alias::new("kind")).eq(8))
            .take();
        let (names, create, replace) = connection
            .fetch_optional::<(Option<String>, bool, bool)>(&action)
            .await?
            .ok_or(Error::ChangedMeanwhile)?;
        let names = names
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or(Error::ChangedMeanwhile)?;
        let fields = WorkflowAction::suggested_names(&names)
            .ok_or(Error::ChangedMeanwhile)?
            .into_iter()
            .map(str::to_owned)
            .collect();
        let doc = Query::select()
            .columns(["current_file_id", "owner_id"].map(Alias::new))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .and_where(Expr::col(Alias::new("deleted_at")).is_null())
            .take();
        if connection
            .fetch_optional::<(i64, Option<i64>)>(&doc)
            .await?
            != Some((self.file, self.owner))
        {
            return Err(Error::ChangedMeanwhile);
        }
        Ok(Rule {
            fields,
            create,
            replace,
        })
    }

    pub(super) async fn actor(&self, connection: &mut Connection) -> Result<Actor, Error> {
        match self.owner {
            Some(user) => Actor::of_user(connection, user)
                .await?
                .ok_or(Error::NotFound),
            None => Ok(Actor::system()),
        }
    }

    async fn review(
        &self,
        archive: &Archive,
        grant: &Permission<'_>,
        id: i64,
    ) -> Result<(Actor, Rule), Error> {
        let mut connection = archive.database().connection().await?;
        let rule = self.rule(&mut connection, grant, id).await?;
        let actor = self.actor(&mut connection).await?;
        Ok((actor, rule))
    }

    async fn suggest(
        &self,
        archive: &Archive,
        task: &Running,
        id: i64,
    ) -> Result<Outcome, AiError> {
        let grant = Permission::read(archive).await?;
        let (actor, rule) = self.review(archive, &grant, id).await?;
        let service = &grant.service;
        let question = Question::read(archive, &actor, id, service).await?;
        if question.version != self.file
            || question.data["text"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
        {
            return Err(AiError::Failed);
        }
        let check = async || {
            let current = Permission::read(archive).await?;
            if current.service != *service {
                return Err(AiError::Settings);
            }
            let (actor, now) = self.review(archive, &current, id).await?;
            if rule != now {
                return Err(AiError::Failed);
            }
            question.recheck_as(archive, &actor, id, service).await?;
            let mut connection = archive.database().connection().await.map_err(Error::from)?;
            if !task.is_ours(&mut connection).await.map_err(Error::from)? {
                return Err(AiError::Failed);
            }
            Ok(())
        };
        let ask = async |purpose: &str, data: Value| {
            let mut retries = 0;
            loop {
                let attempt = async {
                    let request = service
                        .prepare(&grant.models.local, purpose, data.clone())
                        .await?;
                    check().await?;
                    service.call(request).await
                };
                match attempt.await {
                    Err(AiError::Timeout) if retries < 3 => retries += 1,
                    other => return other,
                }
            }
        };
        let raw = ask(question::PURPOSE, question.data.clone()).await?;
        let mut reply = Suggestions::read(&raw, &question.labels)?;
        if let Some(language) = &question.language {
            let translated = ask(answer::TRANSLATE, reply.for_translation(language)).await?;
            reply.translate(&translated, &question.labels)?;
        }
        check().await?;
        let answer = apply::Answer {
            pending: self,
            grant: &grant,
            rule: &rule,
            question: &question,
            reply: &reply,
        };
        Ok(answer.save(archive, task, id).await?)
    }
}

fn failed(reason: &str) -> Unfinished {
    Failure::new("AutomaticSuggestionsError", reason.to_owned()).into()
}

pub(crate) async fn run(imports: &Imports, task: Running) -> Result<Outcome, Unfinished> {
    let Some(id) = task.input_value("document_id").and_then(|id| id.as_i64()) else {
        return Err(failed("The automatic suggestion task has no document."));
    };
    let Some(pending) = task
        .private_input
        .as_deref()
        .and_then(|data| serde_json::from_str::<Pending>(data).ok())
    else {
        return Err(failed("The automatic suggestion task has no workflow."));
    };
    if pending.owner != task.owner_id {
        return Err(failed("The document owner changed."));
    }
    let result = tokio::select! {
        result = pending.suggest(imports.archive(),&task,id)=>result,
        () = task.stopped()=>return Err(Unfinished::Waits),
    };
    result.map_err(|problem| match problem {
        AiError::Disabled | AiError::Settings => {
            failed("Check the AI settings and workflow approval.")
        }
        AiError::Timeout => failed("The model did not respond in time."),
        AiError::Unavailable => failed("The model is unavailable."),
        AiError::Archive(_) | AiError::Failed => failed(
            "The suggestions could not be applied. Check the document, permissions and rule.",
        ),
    })
}
