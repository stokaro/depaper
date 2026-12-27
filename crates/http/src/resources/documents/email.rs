//! Documents as attachments of a mail. The server sends it for the user, with the sender
//! of the installation.

use std::io::Read;
use std::sync::Arc;

use axum::Json;
use axum::http::StatusCode;
use depaper_core::{Action, Kind, OpenedFile, Right, StoredVersion, escaped, reasons};
use depaper_mail::{Attachment, Mail};
use depaper_storage::Folder;
use schemars::JsonSchema;
use serde::Serialize;

use super::files::{name_of, open};
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission, blocking};
use crate::texts::Text;

const DOCUMENTS: &str = "documents";

/// So many bytes are in the files of one mail at most. All of them are in the memory while
/// the mail leaves, and no usual mail server takes more.
const MOST_BYTES: u64 = 100 << 20;

/// So many documents are in one mail at most. All their files are open at the same time, and
/// the system gives the server only so many.
const MOST_DOCUMENTS: usize = 100;

/// So many addresses are in one mail at most.
const MOST_ADDRESSES: usize = 50;

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    [
        Endpoint::new("documents/email/", permission).post("email_documents", send),
        Endpoint::new("documents/{id}/email/", permission).post("email_document", send_one),
    ]
}

/// The mail without its documents.
#[derive(Default)]
struct Letter {
    addresses: Vec<String>,
    subject: String,
    message: String,
    wants_original: bool,
}

impl Letter {
    fn read(fields: &mut Fields<'_>) -> Self {
        let of_addresses = "The mail addresses of all recipients, 50 at most, with commas \
                            between them. Everybody gets the same mail and sees the others";
        let of_archive = "Attaches the archive files. A document without one sends its original. \
                          The default is `true`";
        let addresses = fields.field("addresses").required().about(of_addresses);
        let addresses = addresses.mail_addresses(MOST_ADDRESSES);
        let subject = fields.field("subject").required().exact_text();
        let message = fields.field("message").required().exact_text();
        let wants_archive = fields.field("use_archive_version").about(of_archive);
        Self {
            // Also a form that does not name it gets the archive files.
            wants_original: wants_archive.boolean_or_missing() == Some(false),
            addresses: addresses.unwrap_or_default(),
            subject: subject.unwrap_or_default(),
            message: message.unwrap_or_default(),
        }
    }
}

struct EmailRequest {
    documents: Vec<i64>,
    letter: Letter,
}

impl Input for EmailRequest {
    fn name() -> String {
        "EmailDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let documents = fields.field(DOCUMENTS).required().ids();
        Self {
            documents: documents.unwrap_or_default(),
            letter: Letter::read(fields),
        }
    }
}

struct EmailOneRequest(Letter);

impl Input for EmailOneRequest {
    fn name() -> String {
        "EmailDocument".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self(Letter::read(fields))
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EmailSent")]
struct SentJson {
    /// A sentence for the user
    message: String,
}

async fn send(call: Call, body: Body<EmailRequest>) -> Result<Json<SentJson>, Failure> {
    let EmailRequest { documents, letter } = body.read(&call.request).await?;
    if documents.is_empty() {
        return Err(Failure::invalid(DOCUMENTS, Text::NoDocuments));
    }
    if documents.len() > MOST_DOCUMENTS {
        let most = MOST_DOCUMENTS;
        return Err(Failure::invalid(DOCUMENTS, Text::TooManyForMail { most }));
    }
    deliver(&call, &documents, letter).await
}

async fn send_one(call: Call, body: Body<EmailOneRequest>) -> Result<Json<SentJson>, Failure> {
    let document = call.request.id()?;
    let EmailOneRequest(letter) = body.read(&call.request).await?;
    deliver(&call, &[document], letter).await
}

async fn deliver(
    call: &Call,
    documents: &[i64],
    letter: Letter,
) -> Result<Json<SentJson>, Failure> {
    let state = Arc::clone(&call.request.state);
    let user = call.actor.user_id();
    let recipients = letter.addresses.len();
    let count = state.account_mail.count_recipients(user, recipients);
    let count = count.map_err(|wait| Failure::TooMany {
        wait: wait.as_secs().max(1),
    })?;
    let versions = state.archive.versions_to_send(&call.actor, documents);
    let mut versions = versions.await?;
    // Before the files are in the memory. The mails of others wait here, and not their files.
    let turn = state.account_mail.turn_for_documents().await;
    let attachments = attachments(call, &mut versions, letter.wants_original).await?;
    let mail = Mail {
        to: letter.addresses,
        subject: letter.subject,
        text: letter.message,
        attachments,
    };
    // Also a mail that the mail server refuses counts.
    count.end();
    // Without the addresses. The history of each document has them.
    tracing::info!(
        user,
        documents = documents.len(),
        recipients,
        "a user sends documents by mail"
    );
    let actor = call.actor.clone();
    // If the client goes away now, the mail can still arrive. Then the history has to say it.
    let sending = tokio::spawn(async move {
        let _turn = turn;
        state.account_mail.mailer().send(&mail).await?;
        let noted = state.archive.record_mail(&actor, &versions, &mail.to);
        if let Err(error) = noted.await {
            tracing::error!(
                "documents left with a mail, and their history does not say so: {}",
                reasons(&error)
            );
        }
        Ok::<_, depaper_mail::Error>(())
    });
    match sending.await {
        Ok(Ok(())) => Ok(Json(SentJson {
            message: call.language().text(&Text::MailSent),
        })),
        // The log has the reason already.
        Ok(Err(_)) => Err(not_sent()),
        Err(error) => {
            tracing::error!("a mail ended with a defect: {}", escaped(error));
            Err(not_sent())
        }
    }
}

fn not_sent() -> Failure {
    Failure::Refused(StatusCode::INTERNAL_SERVER_ERROR, Text::MailNotSent)
}

/// Opens all files first, so that nothing is read for a mail that is too large.
async fn attachments(
    call: &Call,
    versions: &mut [StoredVersion],
    wants_original: bool,
) -> Result<Vec<Attachment>, Failure> {
    let mut opened = Vec::new();
    let mut left = MOST_BYTES;
    let mut names = Vec::new();
    for version in versions {
        let folder = match version.archive() {
            Some(_) if !wants_original => Folder::ArchiveFiles,
            _ => Folder::Originals,
        };
        let file = open(&call.request.state, &call.actor, version, folder).await;
        let file = file.map_err(|failure| match failure {
            // For the client, this document is there, and the server has lost its file.
            Failure::Refused(StatusCode::NOT_FOUND, text) => {
                Failure::Refused(StatusCode::INTERNAL_SERVER_ERROR, text)
            }
            failure => failure,
        })?;
        let rest = left.checked_sub(file.metadata.len());
        let too_large = Text::MailTooLarge {
            megabytes: MOST_BYTES >> 20,
        };
        left = rest.ok_or_else(|| Failure::invalid(DOCUMENTS, too_large))?;
        let name = free_name(name_of(version, &file), &names);
        names.push(name.to_lowercase());
        let media_type = match folder {
            Folder::ArchiveFiles => "application/pdf".to_owned(),
            _ => version.mime_type.clone(),
        };
        opened.push((name, media_type, file));
    }
    let read = move || {
        let read = |(name, media_type, file): (String, String, OpenedFile)| {
            let mut content = Vec::new();
            // Nobody may make a file longer after the look at its size.
            let mut source = (&file.file).take(file.metadata.len());
            source.read_to_end(&mut content).map(|_| Attachment {
                name,
                media_type,
                content,
            })
        };
        opened.into_iter().map(read).collect()
    };
    let read: Result<_, std::io::Error> = blocking(read).await;
    read.map_err(|error| {
        tracing::error!("cannot read a document for a mail: {}", escaped(error));
        Failure::Refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            Text::StoredFileUnreadable,
        )
    })
}

/// The name, or the name with a number if another attachment has it already. `taken` has
/// small letters, because some systems do not see a difference.
fn free_name(name: String, taken: &[String]) -> String {
    let is_free = |name: &String| !taken.contains(&name.to_lowercase());
    if is_free(&name) {
        return name;
    }
    let (stem, extension) = match name.rfind('.') {
        Some(place) if place > 0 => name.split_at(place),
        _ => (&*name, ""),
    };
    let mut names = (1..).map(|number: u32| format!("{stem}_{number:02}{extension}"));
    names
        .find(is_free)
        .expect("there are more numbers than names")
}
