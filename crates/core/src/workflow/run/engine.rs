//! The order of the workflows of one event, and what each of them does with a document.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_matching::{Answer, Rules};
use time::OffsetDateTime;

use super::{Arrival, Subject, filters};
use crate::document::FieldQuery;
use crate::document::custom_field::{Definition, read_fields};
use crate::object::visible;
use crate::tree::Tree;
use crate::workflow::{Workflow, WorkflowAction, WorkflowTrigger};
use crate::{Actor, Archive, Error, Kind, Tag, escaped, reasons};

/// The event of a trigger, with the numbers of the API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    ConsumptionStarted = 1,
    DocumentAdded = 2,
    DocumentUpdated = 3,
    Scheduled = 4,
    ByHand = 5,
}

/// The events and the actions that Depaper has.
pub(crate) const EVENTS: [i32; 5] = [
    Event::ConsumptionStarted as i32,
    Event::DocumentAdded as i32,
    Event::DocumentUpdated as i32,
    Event::Scheduled as i32,
    Event::ByHand as i32,
];
pub(crate) const ACTIONS: [i32; 7] = [1, 2, 3, 4, 6, 7, 8];

/// The enabled workflows with a trigger for one event, and what their actions need to know.
pub(crate) struct Workflows {
    event: Event,
    /// In their order.
    workflows: Vec<Workflow>,
    tags: Tree,
    fields: BTreeMap<i64, Definition>,
    /// Whether they run for every document, whatever their triggers say.
    ignores_filters: bool,
    mail_configured: bool,
    approved_rules: BTreeMap<i64, String>,
    webhooks_configured: bool,
}

/// What the workflows of an event have done.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    /// The workflows that ran, in their order, with their names.
    pub ran: Vec<(i64, String)>,
    /// The templates for a title, with the document as it was after their action. The last
    /// one that gives a text counts.
    pub titles: Vec<(String, Subject)>,
    pub messages: Vec<super::delivery::Request>,
    pub suggestions: Vec<crate::configuration::automation::Request>,
    pub trash_after_suggestions: Option<crate::configuration::automation::Trash>,
    /// Only a workflow at the start of an import can ask for remote OCR.
    pub remote_ocr: bool,
    /// Whether the document goes to the trash after everything else.
    pub goes_to_trash: bool,
    /// The actions that Depaper could not run.
    pub left_out: Vec<LeftOut>,
    /// How many workflows did not run although they can be for the document, because the rule
    /// for the text has no answer.
    pub unanswered: usize,
}

/// What the rules for texts say about a document, by the IDs of the triggers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fitting {
    triggers: BTreeSet<i64>,
    /// Nobody can say it for these.
    unknown: BTreeSet<i64>,
    /// Why, if the process for the expressions has failed.
    reason: Option<String>,
}

impl Fitting {
    /// The workflow can be the one that gives the document its owner, so the log names it for
    /// each document.
    fn explain(&self, workflow: &Workflow) {
        tracing::error!(
            workflow = workflow.id,
            "nobody can say whether the rule for the text of the workflow {} fits a document, so \
             it does not run: {}",
            escaped(&workflow.name),
            self.reason
                .as_deref()
                .unwrap_or("its expression has a mistake, or the search for it took too long")
        );
    }
}

/// A skipped action, for the log.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LeftOut {
    pub workflow: i64,
    pub name: String,
    /// What it would do, in words.
    pub action: &'static str,
    /// What an administrator can do to enable it, when supported.
    pub remedy: Option<&'static str>,
    /// Whether the document stays out of the trash because of it.
    pub keeps_document: bool,
}

impl Workflows {
    /// Reads them in a transaction of its own, so that nobody changes one at this moment.
    pub async fn read(archive: &Archive, event: Event) -> Result<Self, Error> {
        let mut transaction = archive.database().begin().await?;
        let workflows = Self::read_these(&mut transaction, event, None).await?;
        transaction.commit().await?;
        Ok(Self {
            mail_configured: archive.workflow_mail.is_some(),
            webhooks_configured: archive.webhooks.is_some(),
            approved_rules: Self::approvals(archive, &workflows).await,
            ..workflows
        })
    }

    async fn approvals(archive: &Archive, these: &Self) -> BTreeMap<i64, String> {
        if these.event == Event::ConsumptionStarted {
            return BTreeMap::new();
        }
        crate::configuration::automation::confirmed(archive, &these.workflows).await
    }

    /// Only this one, if somebody can start it by hand. Without the filters, its triggers do
    /// not count.
    pub async fn read_one(
        archive: &Archive,
        workflow: i64,
        uses_filters: bool,
    ) -> Result<Self, Error> {
        let mut transaction = archive.database().begin().await?;
        let these = Self::read_these(&mut transaction, Event::ByHand, Some(workflow)).await?;
        transaction.commit().await?;
        Ok(Self {
            ignores_filters: !uses_filters,
            approved_rules: Self::approvals(archive, &these).await,
            mail_configured: archive.workflow_mail.is_some(),
            webhooks_configured: archive.webhooks.is_some(),
            ..these
        })
    }

    /// A workflow may have changed while its expressions and templates ran.
    /// Hold its row until the document change commits.
    pub(super) async fn still_enabled(&self, connection: &mut Connection) -> Result<bool, Error> {
        let Some(workflow) = self.workflows.first() else {
            return Ok(false);
        };
        let mut latest = Self::read_these(connection, self.event, Some(workflow.id)).await?;
        if self.event == Event::Scheduled
            && let Some(new) = latest.workflows.first_mut()
        {
            new.triggers
                .retain(|trigger| workflow.triggers.contains(trigger));
        }
        Ok(self.workflows == latest.workflows)
    }

    async fn read_these(
        connection: &mut Connection,
        event: Event,
        only: Option<i64>,
    ) -> Result<Self, Error> {
        let of_event = Query::select()
            .column(Alias::new("workflow_id"))
            .from(Alias::new(Kind::WorkflowTrigger.place().table))
            .and_where(Expr::col(Alias::new("kind")).eq(event as i32))
            .and_where(Expr::col(Alias::new("workflow_id")).is_not_null())
            .take();
        let id = Expr::col(Alias::new("id"));
        let rows = Query::select()
            .columns(
                [
                    "id",
                    "name",
                    "position",
                    "is_enabled",
                    "schedule_needs_review",
                    "mail_revision",
                    "webhook_revision",
                    "ai_revision",
                ]
                .map(Alias::new),
            )
            .from(Alias::new(Kind::Workflow.place().table))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .and_where(id.clone().in_subquery(of_event))
            .and_where_option(only.map(|only| id.eq(only)))
            .order_by(Alias::new("position"), Order::Asc)
            .order_by(Alias::new("id"), Order::Asc)
            .lock(LockType::Share)
            .take();
        // Whoever saves a workflow holds its row. So its triggers and actions below belong
        // together, and two imports do not wait for each other.
        let mut workflows: Vec<Workflow> = connection.fetch_all(&rows).await?;
        let ids: Vec<_> = workflows.iter().map(|workflow| workflow.id).collect();
        let mut triggers = WorkflowTrigger::of_workflows(connection, &ids).await?;
        let mut actions = WorkflowAction::of_workflows(connection, &ids).await?;
        for workflow in &mut workflows {
            workflow.triggers = triggers.remove(&workflow.id).unwrap_or_default();
            workflow
                .triggers
                .retain(|trigger| trigger.kind == event as i32);
            workflow.actions = actions.remove(&workflow.id).unwrap_or_default();
        }
        workflows.retain(|workflow| !workflow.triggers.is_empty());
        Self::with_actions(connection, event, workflows).await
    }

    pub(super) fn all(&self) -> &[Workflow] {
        &self.workflows
    }

    /// One trigger decides both the date and the filters. An earlier trigger
    /// must never run the actions for a document that only matches a later one.
    pub(super) async fn scheduled(
        archive: &Archive,
        workflow: &Workflow,
        trigger: &WorkflowTrigger,
    ) -> Result<Self, Error> {
        let mut one = workflow.clone();
        one.triggers = vec![trigger.clone()];
        let mut connection = archive.database().connection().await?;
        let these = Self::with_actions(&mut connection, Event::Scheduled, vec![one]).await?;
        Ok(Self {
            approved_rules: {
                drop(connection);
                Self::approvals(archive, &these).await
            },
            mail_configured: archive.workflow_mail.is_some(),
            webhooks_configured: archive.webhooks.is_some(),
            ..these
        })
    }

    async fn with_actions(
        connection: &mut Connection,
        event: Event,
        workflows: Vec<Workflow>,
    ) -> Result<Self, Error> {
        let actions = || workflows.iter().flat_map(|workflow| &workflow.actions);
        let fields: BTreeSet<_> = actions()
            .flat_map(|action| action.references.all("assign_custom_fields"))
            .collect();
        let has_tags = actions().any(WorkflowAction::changes_tags);
        let tags = match has_tags {
            true => Tree::read(connection, visible::<Tag>(&Actor::system()), Kind::Tag).await?,
            false => Tree::default(),
        };
        let fields: Vec<_> = fields.into_iter().collect();
        Ok(Self {
            event,
            fields: read_fields(connection, &fields).await?,
            tags,
            workflows,
            ignores_filters: false,
            mail_configured: false,
            webhooks_configured: false,
            approved_rules: BTreeMap::new(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.workflows.is_empty()
    }

    /// The rules for texts of all triggers, with the IDs of the triggers.
    pub fn rules(&self) -> (Vec<i64>, Rules) {
        let workflows = self.workflows.iter().filter(|_| !self.ignores_filters);
        filters::rules(workflows.flat_map(|workflow| &workflow.triggers))
    }

    /// What the rules for the text say, from the answers to [`Self::rules`].
    pub fn fitting(
        &self,
        triggers: &[i64],
        (answers, error): (Vec<Answer>, Option<depaper_matching::Error>),
    ) -> Fitting {
        let mut fitting = Fitting {
            reason: error.map(|error| reasons(&error)),
            ..Fitting::default()
        };
        for (trigger, answer) in triggers.iter().zip(answers) {
            match answer {
                Answer::No => {}
                Answer::Yes(_) => _ = fitting.triggers.insert(*trigger),
                Answer::Mistake(_) | Answer::TooLong | Answer::Stopped(_) | Answer::NotTried => {
                    _ = fitting.unknown.insert(*trigger)
                }
            }
        }
        fitting
    }

    /// The names of the workflows with an expression that Depaper cannot search for, in any
    /// text. `answers` are the ones for [`Self::rules`].
    pub fn with_mistakes(&self, triggers: &[i64], answers: &[Answer]) -> Vec<String> {
        let wrong = triggers.iter().zip(answers);
        let wrong = wrong.filter(|(_, answer)| matches!(answer, Answer::Mistake(_)));
        let wrong: BTreeSet<_> = wrong.map(|(trigger, _)| *trigger).collect();
        let names = self.workflows.iter().filter(|workflow| {
            let mut triggers = workflow.triggers.iter();
            triggers.any(|trigger| wrong.contains(&trigger.id))
        });
        names
            .map(|workflow| escaped(&workflow.name).to_string())
            .collect()
    }

    /// Collects what the workflows assign to a file before its import.
    pub fn begin(&self, file: &Arrival, may_skip: bool) -> (Subject, Outcome) {
        let (mut subject, mut outcome) = (Subject::default(), Outcome::default());
        for workflow in &self.workflows {
            let mut triggers = workflow.triggers.iter();
            if triggers.any(|trigger| trigger.is_for_file(file)) {
                self.act(workflow, &mut subject, &mut outcome);
                if may_skip && outcome.goes_to_trash {
                    break;
                }
            }
        }
        (subject, outcome)
    }

    /// Runs the workflows for a document. `name` is the original name of its file, and
    /// `fitting` says which rules fit its text.
    pub async fn run(
        &self,
        connection: &mut Connection,
        subject: &mut Subject,
        name: &str,
        fitting: &Fitting,
    ) -> Result<Outcome, Error> {
        let mut outcome = Outcome::default();
        for workflow in &self.workflows {
            let (mut is_for, mut can_be_for) = (self.ignores_filters, false);
            let triggers = workflow.triggers.iter().filter(|_| !self.ignores_filters);
            for trigger in triggers {
                let is_unknown = fitting.unknown.contains(&trigger.id);
                let fits_text = is_unknown
                    || trigger.rule().is_none()
                    || fitting.triggers.contains(&trigger.id);
                let fits = trigger.is_for(subject, name, fits_text)
                    && fits_query(connection, workflow, trigger, subject).await?;
                can_be_for |= fits && is_unknown;
                is_for = fits && !is_unknown;
                if is_for {
                    break;
                }
            }
            if is_for {
                self.act(workflow, subject, &mut outcome);
            } else if can_be_for {
                outcome.unanswered += 1;
                fitting.explain(workflow);
            }
            if outcome.goes_to_trash {
                break;
            }
        }
        Ok(outcome)
    }

    fn act(&self, workflow: &Workflow, subject: &mut Subject, outcome: &mut Outcome) {
        outcome.ran.push((workflow.id, workflow.name.clone()));
        let mut missing = Vec::new();
        let mut goes_to_trash = false;
        for action in &workflow.actions {
            match action.work() {
                Work::Assign => {
                    subject.assign(action, &self.tags, |id| self.fields.get(&id));
                    if let Some(title) = &action.assign_title {
                        outcome.titles.push((title.clone(), subject.clone()));
                    }
                }
                Work::Remove => subject.remove(action, &self.tags),
                Work::Mail => {
                    if let (true, Some(revision), Some(mail)) =
                        (self.mail_configured, &workflow.mail_revision, &action.email)
                    {
                        outcome.messages.push(super::delivery::Request {
                            workflow: workflow.id,
                            action: action.id,
                            titles_before: outcome.titles.len(),
                            revision: revision.clone(),
                            message: super::delivery::Message::Mail(mail.clone()),
                            subject: subject.clone(),
                        });
                    } else {
                        let remedy = if !self.mail_configured {
                            "An administrator must configure PAPERLESS_EMAIL_HOST"
                        } else {
                            "A local administrator must review and save the mail action"
                        };
                        missing.push(("send a mail", Some(remedy)));
                    }
                }
                Work::Webhook => {
                    if let (true, Some(revision), Some(hook)) = (
                        self.webhooks_configured,
                        &workflow.webhook_revision,
                        &action.webhook,
                    ) {
                        outcome.messages.push(super::delivery::Request {
                            workflow: workflow.id,
                            action: action.id,
                            titles_before: outcome.titles.len(),
                            revision: revision.clone(),
                            message: super::delivery::Message::Webhook(hook.clone()),
                            subject: subject.clone(),
                        });
                    } else {
                        missing.push((
                            "send a web request",
                            Some("A local administrator must review and confirm the webhooks"),
                        ));
                    }
                }
                Work::Trash => goes_to_trash = true,
                Work::RemoteOcr if self.event == Event::ConsumptionStarted => {
                    outcome.remote_ocr = true;
                }
                Work::RemoteOcr => missing.push(("read the text with a service", None)),
                Work::Suggest if self.event == Event::ConsumptionStarted => {}
                Work::Suggest => {
                    if let Some(request) = crate::configuration::automation::Request::new(
                        &self.approved_rules,
                        workflow.id,
                        action,
                    ) {
                        outcome.suggestions.push(request);
                    } else {
                        missing.push((
                            "apply suggestions of a language model",
                            Some("Check the fields and local approval with depaper check --ai"),
                        ));
                    }
                }
                Work::Missing(action) => missing.push((action, None)),
            }
        }
        // A delivery that expects an imported document must not silently get
        // the private, unprocessed input instead.
        if goes_to_trash
            && self.event == Event::ConsumptionStarted
            && outcome
                .messages
                .iter()
                .any(|request| match &request.message {
                    super::delivery::Message::Mail(mail) => mail.include_document,
                    super::delivery::Message::Webhook(hook) => {
                        hook.include_document && hook.use_params
                    }
                })
        {
            missing.push((
                "skip the import while an attachment needs the document",
                None,
            ));
        }
        // Somebody sends a document away and then throws it away. Without the first step, it
        // would only be gone. The trash is always the last step, wherever it is in the list.
        let stays = goes_to_trash && !missing.is_empty();
        outcome.goes_to_trash |= goes_to_trash && !stays;
        if goes_to_trash && !stays && !outcome.suggestions.is_empty() {
            outcome.trash_after_suggestions =
                Some(crate::configuration::automation::Trash::for_rule(workflow));
        }
        outcome
            .left_out
            .extend(missing.into_iter().map(|(action, remedy)| LeftOut {
                workflow: workflow.id,
                name: workflow.name.clone(),
                action,
                remedy,
                keeps_document: stays,
            }));
    }
}

/// What an action does, as far as Depaper knows it.
enum Work {
    Assign,
    Remove,
    Mail,
    Webhook,
    Trash,
    RemoteOcr,
    Suggest,
    Missing(&'static str),
}

impl WorkflowAction {
    fn work(&self) -> Work {
        match self.kind {
            1 => Work::Assign,
            2 => Work::Remove,
            3 => Work::Mail,
            4 => Work::Webhook,
            5 => Work::Missing("remove the password of the file"),
            6 => Work::Trash,
            7 => Work::RemoteOcr,
            8 => Work::Suggest,
            _ => Work::Missing("do something that Depaper does not know"),
        }
    }

    fn changes_tags(&self) -> bool {
        let has = |field| !self.references.all(field).is_empty();
        has("assign_tags") || has("remove_tags")
    }
}

/// Whether the query for custom fields finds the document. A query that does not work any
/// more fits nothing: without the filter, the workflow would act on more documents.
async fn fits_query(
    connection: &mut Connection,
    workflow: &Workflow,
    trigger: &WorkflowTrigger,
    subject: &Subject,
) -> Result<bool, Error> {
    let Some(query) = &trigger.filter_custom_field_query else {
        return Ok(true);
    };
    let today = OffsetDateTime::now_utc().date();
    let system = Actor::system();
    let fits = match FieldQuery::read(query) {
        Ok(query) => {
            query
                .fits(&system, connection, today, &subject.fields)
                .await
        }
        Err(problem) => Err(problem.into()),
    };
    match fits {
        Err(Error::WrongQuery(problem)) => {
            tracing::warn!(
                workflow = workflow.id,
                "the workflow {} does not run, because its query for custom fields has a mistake: \
                 {:?}",
                escaped(&workflow.name),
                problem.message
            );
            Ok(false)
        }
        fits => fits,
    }
}
