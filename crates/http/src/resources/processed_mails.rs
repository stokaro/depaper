//! What happened to each mail that a rule has taken.

use axum::Json;
use depaper_core::{Action, Kind, Order, ProcessedMail, Right};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Filters, Input, Permission, Resource, readable,
};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ProcessedMail")]
pub(crate) struct ProcessedMailJson {
    id: i64,
    /// The owner of the mail rule at that time
    owner: Option<i64>,
    /// The ID of the mail rule
    rule: i64,
    folder: String,
    /// The number of the mail on the mail server
    uid: String,
    subject: String,
    /// The time in the mail. It is in the year 1900 for a mail without one
    #[schemars(extend("format" = "date-time"))]
    received: String,
    #[schemars(extend("format" = "date-time"))]
    processed: String,
    /// `SUCCESS`, `FAILED` or `PROCESSED_WO_CONSUMPTION`
    status: String,
    /// Why it failed. A mail with another status can also have a note here, for
    /// example about a file that Depaper cannot import
    error: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DeletedProcessedMails")]
struct DeletedJson {
    /// Always `OK`
    result: &'static str,
    /// The numbers of the request
    deleted_mail_ids: Vec<i64>,
}

struct Chosen {
    mail_ids: Option<Vec<i64>>,
}

impl Input for Chosen {
    fn name() -> String {
        "DeleteProcessedMails".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            mail_ids: fields.field("mail_ids").ids(),
        }
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let [list, one] = readable::<ProcessedMail>();
    let right = Permission::Always(Right::To(Action::Delete, Kind::ProcessedMail));
    let delete = Endpoint::new("processed_mail/bulk_delete/", right).post("bulk_delete", delete);
    [list, one, delete]
}

async fn delete(call: Call, body: Body<Chosen>) -> Result<Json<DeletedJson>, Failure> {
    let ids = body.read(&call.request).await?.mail_ids.unwrap_or_default();
    let archive = &call.request.state.archive;
    archive.forget_mails(&call.actor, &ids).await?;
    Ok(Json(DeletedJson {
        result: "OK",
        deleted_mail_ids: ids,
    }))
}

impl Resource for ProcessedMail {
    const PATHS: [&'static str; 2] = ["processed_mail/", "processed_mail/{id}/"];
    type Json = ProcessedMailJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("processed", Self::BY_PROCESSED),
        ("received", Self::BY_RECEIVED),
        ("status", Self::BY_STATUS),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] =
        &[Self::BY_PROCESSED.descending(), Self::BY_ID.descending()];

    fn json(self, call: &Call) -> Result<ProcessedMailJson, Failure> {
        Ok(ProcessedMailJson {
            id: self.id,
            owner: self.owner_id,
            rule: self.rule_id,
            folder: self.folder,
            uid: self.uid,
            subject: self.subject,
            received: call.local_time(self.received_at),
            processed: call.local_time(self.processed_at),
            status: self.status,
            error: self.error,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.number("rule", "The ID of a mail rule", Self::of_rule);
        let status = Self::STATUS.join("`, `");
        filters.text("status", format!("One of `{status}`"), |status| {
            Self::with_status(&status)
        });
    }
}
