//! A workflow fixes the text at the action. Its transaction queues a sealed
//! copy. Only a committed row can reach the network.

mod worker;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_file_names::{Placeholders, Runner};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::{Outcome, Subject};
use crate::document::naming::{About, placeholders};
use crate::document::parts::FILES;
use crate::import::blocking;
use crate::object::Change;
use crate::secret::Place;
use crate::{Error, Imports, Secret, WorkflowEmail, now};

const TABLE: &str = "depaper_workflow_deliveries";
const LIMIT: i32 = 200;

#[derive(Debug)]
pub(crate) struct Request {
    pub workflow: i64,
    pub action: i64,
    pub titles_before: usize,
    pub revision: String,
    pub mail: WorkflowEmail,
    pub subject: Subject,
}

#[derive(Clone, Serialize, Deserialize)]
struct Letter {
    revision: String,
    to: Vec<String>,
    subject: String,
    text: String,
    original: Option<String>,
    checksum: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Prepared {
    id: String,
    workflow: i64,
    letter: Letter,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("workflow", &self.workflow)
            .finish_non_exhaustive()
    }
}

impl Prepared {
    pub fn needs_file(&self) -> bool {
        self.letter.original.is_some()
    }
}

impl Imports {
    pub(crate) async fn prepare_mail(
        &self,
        outcome: &Outcome,
        about: &About<'_>,
        title: &str,
        task: Option<i64>,
    ) -> Result<Vec<Prepared>, Error> {
        if outcome.messages.is_empty() {
            return Ok(Vec::new());
        }
        let Some((_, address)) = &self.archive().workflow_mail else {
            for request in &outcome.messages {
                tracing::error!(
                    workflow = request.workflow,
                    "a workflow cannot send mail without PAPERLESS_EMAIL_HOST"
                );
            }
            return Ok(Vec::new());
        };
        let mut work = Vec::new();
        let mut connection = self.archive().database().connection().await?;
        let zone = &self.settings().time_zone;
        let mut titles = Vec::new();
        let last = outcome
            .messages
            .last()
            .map_or(0, |request| request.titles_before);
        for (template, subject) in &outcome.titles[..last] {
            let known = placeholders(&mut connection, zone, subject, about).await?;
            titles.push((template.clone(), known));
        }
        for request in &outcome.messages {
            let mut known = placeholders(&mut connection, zone, &request.subject, about).await?;
            let document = known.document.get_or_insert_default();
            document.title = title.into();
            if let (Some((_, id)), Some(base)) = (about.created_and_id, address) {
                document.url = format!("{base}/documents/{id}/");
            }
            // An early notification has to survive a retry of the same import.
            let id = match task {
                Some(task) => format!("start-{task}-{}", request.action),
                None => Uuid::new_v4().to_string(),
            };
            work.push((
                id,
                request.workflow,
                request.titles_before,
                request.revision.clone(),
                request.mail.clone(),
                known,
            ));
        }
        drop(connection);
        let name = about.name.to_owned();
        let program = self.own_program().to_owned();
        let rendered = blocking(move || {
            let mut runner = Runner::new(program);
            let mut titles = titles.into_iter().enumerate().peekable();
            let mut assigned = None;
            work.into_iter()
                .map(|(id, workflow, before, revision, mail, mut known)| {
                    while let Some((_, (template, values))) =
                        titles.next_if(|(index, _)| *index < before)
                    {
                        if let Ok(value) = runner.text(&template, &values)
                            && !value.trim().is_empty()
                        {
                            assigned = Some(
                                value
                                    .chars()
                                    .take(crate::Document::LONGEST_TITLE)
                                    .collect::<String>(),
                            );
                        }
                    }
                    if let Some(title) = &assigned {
                        known
                            .document
                            .get_or_insert_default()
                            .title
                            .clone_from(title);
                    }
                    let letter =
                        render(&mut runner, revision, mail, known, &name).ok_or(workflow)?;
                    Ok(Prepared {
                        id,
                        workflow,
                        letter,
                    })
                })
                .collect::<Vec<_>>()
        })
        .await;
        Ok(rendered
            .into_iter()
            .filter_map(|made: Result<Prepared, i64>| {
                made.inspect_err(|workflow| {
                    tracing::error!(
                        workflow,
                        "a workflow mail has an invalid template or recipient list"
                    )
                })
                .ok()
            })
            .collect())
    }
}

fn render(
    runner: &mut Runner,
    revision: String,
    mail: WorkflowEmail,
    known: Placeholders,
    name: &str,
) -> Option<Letter> {
    let to: Vec<_> = mail
        .recipients
        .split(',')
        .map(|s| s.trim().to_owned())
        .collect();
    if to.len() > LIMIT as usize || to.iter().any(String::is_empty) {
        return None;
    }
    Some(Letter {
        revision,
        to,
        subject: runner.text(&mail.subject, &known).ok()?,
        text: runner.text(&mail.body, &known).ok()?,
        original: mail.include_document.then(|| name.to_owned()),
        checksum: None,
    })
}

fn place(id: &str, workflow: i64, document: Option<i64>, recipients: i32) -> Place {
    Place::new(
        TABLE,
        workflow,
        "payload",
        &[json!(id), json!(document), json!(recipients)],
    )
}

fn column(name: &'static str) -> Expr {
    Expr::col(Alias::new(name))
}

/// Serialize decisions about the same workflow across servers.
async fn approved(connection: &mut Connection, workflow: i64) -> Result<Option<String>, Error> {
    let query = Query::select()
        .column(Alias::new("mail_revision"))
        .and_where(column("is_enabled").eq(true))
        .from(Alias::new("depaper_workflows"))
        .and_where(column("id").eq(workflow))
        .lock(LockType::Update)
        .take();
    let row: Option<(Option<String>,)> = connection.fetch_optional(&query).await?;
    Ok(row.and_then(|(revision,)| revision))
}

pub(crate) async fn enqueue(
    change: &mut Change<'_>,
    document: Option<i64>,
    deliveries: &[Prepared],
) -> Result<bool, Error> {
    let mut complete = true;
    for delivery in deliveries {
        let workflow = delivery.workflow;
        if approved(change.connection, workflow).await?.as_ref() != Some(&delivery.letter.revision)
        {
            complete = false;
            continue;
        }
        let id = &delivery.id;
        let existing = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(TABLE))
            .and_where(column("id").eq(id))
            .lock(LockType::Update)
            .take();
        if change
            .connection
            .fetch_optional::<(String,)>(&existing)
            .await?
            .is_some()
        {
            continue;
        }
        let mut letter = delivery.letter.clone();
        if delivery.needs_file() {
            let id = document.ok_or(Error::NotFound)?;
            let checksum = Query::select()
                .column(Alias::new("checksum"))
                .from(Alias::new(FILES))
                .and_where(column("document_id").eq(id))
                .and_where(column("id").eq(id))
                .take();
            let (checksum,): (String,) = change.connection.fetch_one(&checksum).await?;
            letter.checksum = Some(checksum);
        }
        let recipients = i32::try_from(letter.to.len()).expect("the list is bounded");
        let text = Secret::new(json!(letter).to_string());
        let sealed = change
            .seal()?
            .close(&text, &place(id, workflow, document, recipients))?;
        let created = now();
        let insert = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(
                [
                    "id",
                    "workflow_id",
                    "document_id",
                    "payload",
                    "recipients",
                    "created_at",
                    "try_at",
                    "attempts",
                ]
                .map(Alias::new),
            )
            .values_panic([
                Expr::val(id),
                workflow.into(),
                document.into(),
                sealed.into(),
                recipients.into(),
                created.into(),
                created.into(),
                0.into(),
            ])
            .take();
        change.connection.execute(&insert).await?;
    }
    Ok(complete)
}
