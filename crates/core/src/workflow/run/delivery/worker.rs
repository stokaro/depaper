//! A short transaction reserves a delivery. No database connection is
//! held during delivery. A process that stops leaves its claim to expire.

use std::io::Read;
use std::time::Duration;

use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_mail::{Attachment, Mail};
use depaper_storage::Folder;
use serde_json::json;
use tokio::time::sleep;
use uuid::Uuid;

use super::{LIMIT, Letter, TABLE, approved, column, place, revision_column};
use crate::document::parts::FILES;
use crate::document::stored::one_stored;
use crate::history::{self, NOTHING, UPDATE};
use crate::import::{blocking, checksum};
use crate::object::repeated;
use crate::{Actor, Error, FileCheck, WebhookResult, WorkflowRuns, now, reasons};

const MINUTE: i64 = 60_000_000;
const HOUR: i64 = 60 * MINUTE;
const AGE: i64 = 48 * HOUR;
const MAX_SIZE: u64 = 100 << 20;
const WEBHOOK_ATTEMPTS: i32 = 4;
const WAIT: Duration = Duration::from_secs(2);

#[derive(FromRow)]
struct Waiting {
    id: String,
    workflow_id: i64,
    document_id: Option<i64>,
    recipients: i32,
    payload: String,
    created_at: i64,
    attempts: i32,
}

struct Claimed {
    row: Waiting,
    token: String,
    revision: String,
}

enum Next {
    Nothing,
    Changed,
    Send(Claimed),
}

enum Outcome {
    Sent(Vec<String>),
    WebhookDelivered,
    Retry,
    Failed(&'static str),
}

fn delay(attempts: i32) -> i64 {
    match attempts {
        0 => MINUTE,
        1 => 5 * MINUTE,
        2 => 15 * MINUTE,
        3 => HOUR,
        _ => 4 * HOUR,
    }
}

impl WorkflowRuns {
    pub(in crate::workflow::run) async fn run_deliveries(&self) {
        loop {
            if let Err(error) = self.deliver_waiting().await {
                tracing::error!("workflow deliveries must wait: {}", reasons(&error));
            }
            sleep(WAIT).await;
        }
    }

    /// Sends the messages that are due and returns how many attempts were made.
    ///
    /// # Errors
    ///
    /// The database could not reserve or finish a delivery.
    pub async fn deliver_waiting(&self) -> Result<usize, Error> {
        let archive = self.0.archive();
        if archive.workflow_mail.is_none() && archive.webhooks.is_none() {
            return Ok(0);
        }
        let old = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(column("created_at").lt(now() - AGE))
            .and_where(
                column("charged_at")
                    .is_null()
                    .or(column("charged_at").lte(now() - HOUR)),
            )
            .and_where(column("payload").is_null())
            .take();
        archive.database().connection().await?.execute(&old).await?;
        let mut count = 0;
        loop {
            let _permit = archive.turn_for_document_mail().await;
            let claimed = match repeated(|| self.claim(now())).await? {
                Next::Nothing => return Ok(count),
                Next::Changed => continue,
                Next::Send(claimed) => claimed,
            };
            let result = self.send(&claimed).await;
            // Do not repeat the delivery when only the database transaction has to start over.
            repeated(|| self.finish(&claimed, &result)).await?;
            count += 1;
        }
    }

    async fn claim(&self, time: i64) -> Result<Next, Error> {
        let due = || {
            column("try_at")
                .lte(time)
                .and(column("payload").is_not_null())
        };
        let archive = self.0.archive();
        let mut next = Query::select()
            .columns(["id", "workflow_id", "recipients"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(due())
            .order_by(Alias::new("try_at"), Order::Asc)
            .order_by(Alias::new("id"), Order::Asc)
            .limit(1)
            .take();
        // A server without SMTP can still deliver webhooks. Leave mail
        // intact for a server with a mailer and vice versa.
        if archive.workflow_mail.is_none() {
            next.and_where(column("recipients").eq(0));
        }
        if archive.webhooks.is_none() {
            next.and_where(column("recipients").gt(0));
        }
        let db = archive.database();
        let candidate: Option<(String, i64, i32)> =
            db.connection().await?.fetch_optional(&next).await?;
        let Some((id, workflow, recipients)) = candidate else {
            return Ok(Next::Nothing);
        };
        let mut transaction = db.begin().await?;
        let Some(revision) = approved(&mut transaction, workflow, recipients).await? else {
            let delete = Query::delete()
                .from_table(Alias::new(TABLE))
                .and_where(column("id").eq(id))
                .and_where(due())
                .take();
            transaction.execute(&delete).await?;
            transaction.commit().await?;
            return Ok(Next::Changed);
        };
        let query = Query::select()
            .columns(
                [
                    "id",
                    "workflow_id",
                    "document_id",
                    "recipients",
                    "payload",
                    "created_at",
                    "attempts",
                ]
                .map(Alias::new),
            )
            .from(Alias::new(TABLE))
            .and_where(column("id").eq(&id))
            .and_where(column("recipients").eq(recipients))
            .and_where(due())
            .lock(LockType::Update)
            .take();
        let Some(row): Option<Waiting> = transaction.fetch_optional(&query).await? else {
            return Ok(Next::Changed);
        };
        let token = Uuid::new_v4().to_string();
        let mut reserve = Query::update()
            .table(Alias::new(TABLE))
            .and_where(column("id").eq(&id))
            .take();
        if time < row.created_at.saturating_add(AGE) && (1..=LIMIT).contains(&row.recipients) {
            let used = Query::select()
                .columns(["charged_at", "recipients"].map(Alias::new))
                .from(Alias::new(TABLE))
                .and_where(column("workflow_id").eq(workflow))
                .and_where(column("id").ne(&id))
                .and_where(column("charged_at").gt(time - HOUR))
                .and_where(column("recipients").gt(0))
                .order_by(Alias::new("charged_at"), Order::Asc)
                .lock(LockType::Update)
                .take();
            let charges: Vec<(i64, i32)> = transaction.fetch_all(&used).await?;
            if let Some(until) = next_hour(row.recipients, &charges) {
                let warned = Query::select()
                    .column(Alias::new("id"))
                    .from(Alias::new(TABLE))
                    .and_where(column("workflow_id").eq(workflow))
                    .and_where(column("warned_at").gt(time - HOUR))
                    .limit(1)
                    .take();
                if transaction
                    .fetch_optional::<(String,)>(&warned)
                    .await?
                    .is_none()
                {
                    let pending = Query::select()
                        .expr(column("id").count())
                        .from(Alias::new(TABLE))
                        .and_where(column("workflow_id").eq(workflow))
                        .and_where(column("payload").is_not_null())
                        .and_where(column("recipients").gt(0))
                        .take();
                    let (waiting,): (i64,) = transaction.fetch_one(&pending).await?;
                    tracing::warn!(
                        workflow,
                        waiting,
                        "the hourly limit of 200 recipients was reached. Turn off the workflow to cancel waiting mail"
                    );
                    reserve.value(Alias::new("warned_at"), time);
                }
                // Once the last slot is taken, no other message can leave.
                // Leave older entries due for expiration at their own deadlines.
                if let Some(first) = next_hour(1, &charges) {
                    let defer = Query::update()
                        .table(Alias::new(TABLE))
                        .value(Alias::new("try_at"), first)
                        .and_where(column("workflow_id").eq(workflow))
                        .and_where(column("created_at").gte(first - AGE))
                        .and_where(column("recipients").gt(0))
                        .and_where(due())
                        .take();
                    transaction.execute(&defer).await?;
                }
                reserve.value(
                    Alias::new("try_at"),
                    std::cmp::min(until, row.created_at.saturating_add(AGE)),
                );
                transaction.execute(&reserve).await?;
                transaction.commit().await?;
                return Ok(Next::Changed);
            }
        }
        // The SMTP limit is 15 minutes. Leave additional time for the attachment.
        reserve
            .value(Alias::new("claim"), &token)
            .value(Alias::new("try_at"), time + 20 * MINUTE)
            .value(Alias::new("charged_at"), time);
        transaction.execute(&reserve).await?;
        transaction.commit().await?;
        Ok(Next::Send(Claimed {
            row,
            token,
            revision,
        }))
    }

    async fn send(&self, claimed: &Claimed) -> Outcome {
        let row = &claimed.row;
        if row.recipients == 0 && row.attempts >= WEBHOOK_ATTEMPTS {
            return Outcome::Failed("the webhook already used four attempts");
        }
        if now() >= row.created_at.saturating_add(AGE) {
            return Outcome::Failed("the delivery has waited two days");
        }
        let Some(letter) = self.read_letter(row) else {
            return Outcome::Failed("the sealed delivery cannot be read");
        };
        if letter.revision != claimed.revision {
            return Outcome::Failed("the workflow was changed");
        }
        let attachment = if let Some(name) = letter.original {
            let Some(document) = row.document_id else {
                return Outcome::Failed("the document is missing");
            };
            let Some(checksum) = letter.checksum else {
                return Outcome::Failed("the checksum is missing");
            };
            match self.attachment(document, name, &checksum).await {
                Ok(file) => Some(file),
                Err(result) => return result,
            }
        } else {
            None
        };
        // Renew the claim after reading the file. The transfer needs a full SMTP
        // timeout even if another server took the original lease to its deadline.
        let time = now();
        if time >= row.created_at.saturating_add(AGE) {
            return Outcome::Failed("the delivery has waited two days");
        }
        let current_rule = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_workflows"))
            .and_where(column("id").eq(row.workflow_id))
            .and_where(column("is_enabled").eq(true))
            .and_where(column(revision_column(row.recipients)).eq(&claimed.revision))
            .take();
        // Count a POST before handing it to the network. The worker may stop
        // while the receiver is processing it. A retry records the same count
        // from the original claim when it sets the next due time.
        let attempts = if row.recipients == 0 {
            row.attempts + 1
        } else {
            row.attempts
        };
        let query = Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("try_at"), time + 20 * MINUTE)
            .value(Alias::new("charged_at"), time)
            .value(Alias::new("attempts"), attempts)
            .and_where(column("id").eq(&row.id))
            .and_where(column("workflow_id").in_subquery(current_rule))
            .and_where(column("claim").eq(&claimed.token))
            .and_where(column("payload").is_not_null())
            .and_where(column("try_at").gt(time))
            .take();
        let current = async {
            self.0
                .archive()
                .database()
                .connection()
                .await?
                .execute(&query)
                .await
        };
        match current.await {
            Ok(1) => {}
            Ok(_) | Err(_) => return Outcome::Retry,
        }
        let archive = self.0.archive();
        if let Some(request) = letter.hook {
            let Some(sender) = &archive.webhooks else {
                return Outcome::Failed("the webhook sender is not configured");
            };
            return match sender.send(request, attachment).await {
                WebhookResult::Delivered => Outcome::WebhookDelivered,
                WebhookResult::Rejected => Outcome::Retry,
                WebhookResult::NoDelivery => Outcome::Failed("the webhook could not be sent"),
            };
        }
        let Some(mailer) = &archive.workflow_mail else {
            return Outcome::Failed("mail is not configured");
        };
        let mail = Mail {
            to: letter.to,
            subject: letter.subject,
            text: letter.text,
            attachments: attachment.into_iter().collect(),
        };
        match mailer.send_without_logging(&mail).await {
            Ok(()) => Outcome::Sent(mail.to),
            Err(error)
                if error.refused_delivery()
                    || matches!(
                        error,
                        depaper_mail::Error::Recipient(_)
                            | depaper_mail::Error::NoRecipient
                            | depaper_mail::Error::Format(_)
                    ) =>
            {
                Outcome::Failed("the recipient or message was refused")
            }
            Err(_) => Outcome::Retry,
        }
    }

    fn read_letter(&self, row: &Waiting) -> Option<Letter> {
        let place = place(&row.id, row.workflow_id, row.document_id, row.recipients);
        let text = self
            .0
            .archive()
            .seal()
            .ok()?
            .open(&row.payload, &place)
            .ok()?;
        let letter: Letter = serde_json::from_str(text.expose()).ok()?;
        if letter.hook.is_some() != (row.recipients == 0) {
            return None;
        }
        (i32::try_from(letter.to.len()).ok() == Some(row.recipients)).then_some(letter)
    }

    async fn attachment(
        &self,
        id: i64,
        name: String,
        expected: &str,
    ) -> Result<Attachment, Outcome> {
        let archive = self.0.archive();
        let system = Actor::system();
        // A workflow can put a document into the trash after queuing its mail.
        let file = |name| Expr::col((Alias::new(FILES), Alias::new(name)));
        let version = file("document_id").eq(id).and(file("id").eq(id));
        let mut connection = archive
            .database()
            .connection()
            .await
            .map_err(|_| Outcome::Retry)?;
        let mut stored = one_stored(&mut connection, &system, version)
            .await
            .map_err(|_| Outcome::Retry)?;
        drop(connection);
        if stored.checksum != expected {
            return Err(Outcome::Failed("the original has changed"));
        }
        let opened = archive
            .open_version(&system, self.0.media(), &mut stored, Folder::Originals)
            .await
            .map_err(|_| Outcome::Retry)?;
        if opened.check == FileCheck::Other || opened.metadata.len() > MAX_SIZE {
            return Err(Outcome::Failed("the original is too large or has changed"));
        }
        let expected = expected.to_owned();
        blocking(move || {
            let mut content = Vec::new();
            opened
                .file
                .take(MAX_SIZE + 1)
                .read_to_end(&mut content)
                .map_err(|_| Outcome::Retry)?;
            let sum = checksum(&mut content.as_slice(), || false).map_err(|_| Outcome::Retry)?;
            if content.len() as u64 > MAX_SIZE || sum != expected {
                return Err(Outcome::Failed("the original is too large or has changed"));
            }
            Ok(Attachment {
                name,
                media_type: stored.mime_type,
                content,
            })
        })
        .await
    }

    async fn finish(&self, claimed: &Claimed, outcome: &Outcome) -> Result<(), Error> {
        let row = &claimed.row;
        let archive = self.0.archive();
        let mut transaction = archive.database().begin().await?;
        // A workflow can disappear during SMTP. The document's history still
        // records any accepted message if that document still exists.
        if let (Outcome::Sent(to), Some(id)) = (outcome, row.document_id) {
            let document = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new("depaper_documents"))
                .and_where(column("id").eq(id))
                .lock(LockType::Share)
                .take();
            if transaction
                .fetch_optional::<(i64,)>(&document)
                .await?
                .is_some()
            {
                let actor = Actor::system();
                let mut change = archive.change(&mut transaction, &actor);
                let values = json!({"Email Sent": [NOTHING, to.join(", ")], "Workflow": [NOTHING, row.workflow_id.to_string()]});
                history::record(&mut change, UPDATE, id, id, &values).await?;
            }
        }
        let time = now();
        let mut update = Query::update()
            .table(Alias::new(TABLE))
            .and_where(column("id").eq(&row.id))
            .and_where(column("claim").eq(&claimed.token))
            .value(Alias::new("claim"), Option::<String>::None)
            .take();
        let retry = matches!(outcome, Outcome::Retry)
            && time < row.created_at.saturating_add(AGE)
            && (row.recipients != 0 || row.attempts < WEBHOOK_ATTEMPTS - 1);
        if retry {
            update
                .value(Alias::new("attempts"), row.attempts.saturating_add(1))
                .value(
                    Alias::new("try_at"),
                    std::cmp::min(
                        time + delay(row.attempts),
                        row.created_at.saturating_add(AGE),
                    ),
                )
                .value(Alias::new("charged_at"), Option::<i64>::None);
        } else {
            // After delivery the receipt belongs only to the workflow. Purging
            // the document must not free a place in this hour's budget.
            let charged = matches!(outcome, Outcome::Sent(_)).then_some(time);
            update
                .value(Alias::new("payload"), Option::<String>::None)
                .value(Alias::new("document_id"), Option::<i64>::None)
                .value(Alias::new("charged_at"), charged);
        }
        let changed = transaction.execute(&update).await?;
        if changed != 0 {
            match outcome {
                Outcome::Sent(_) | Outcome::WebhookDelivered => {}
                Outcome::Retry if !retry && row.recipients == 0 => tracing::error!(
                    workflow = row.workflow_id,
                    document = row.document_id,
                    "a workflow webhook ran out of attempts or time"
                ),
                Outcome::Retry if !retry => tracing::error!(
                    workflow = row.workflow_id,
                    document = row.document_id,
                    "a workflow mail could not leave within two days"
                ),
                Outcome::Retry => tracing::warn!(
                    workflow = row.workflow_id,
                    document = row.document_id,
                    "a workflow delivery will be tried again"
                ),
                Outcome::Failed(reason) => tracing::error!(
                    workflow = row.workflow_id,
                    document = row.document_id,
                    "a workflow delivery failed: {reason}"
                ),
            }
        }
        transaction.commit().await?;
        Ok(())
    }
}

/// Return the earliest moment when the whole recipient list fits.
fn next_hour(recipients: i32, charges: &[(i64, i32)]) -> Option<i64> {
    let mut total = recipients;
    for &(time, count) in charges.iter().rev() {
        total = total.saturating_add(count);
        if total > LIMIT {
            return Some(time.saturating_add(HOUR));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_until_the_last_attempt() {
        assert_eq!(
            [0, 1, 2, 3, 4, 15].map(|n| delay(n) / MINUTE),
            [1, 5, 15, 60, 240, 240]
        );
    }

    #[test]
    fn the_whole_message_waits_for_enough_addresses() {
        let charges = [(10, 5), (11, 10), (12, 180)];
        assert_eq!(next_hour(5, &charges), None);
        assert_eq!(next_hour(6, &charges), Some(10 + HOUR));
        assert_eq!(next_hour(15, &charges), Some(11 + HOUR));
        assert_eq!(next_hour(21, &charges), Some(12 + HOUR));
    }
}
