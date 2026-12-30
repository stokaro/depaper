//! Send changes to the owner, also when somebody else made the change.

use std::{net::IpAddr, sync::Arc};

use axum::{
    Router,
    extract::{Request, State as Shared},
    middleware::{self, Next},
    response::Response,
};
use depaper_core::{AccountChange, AccountNotice};
use depaper_mail::{Error, Mail};

use super::{State, Visit, afterward};
use crate::texts::{Language, Text};

pub(crate) fn around(router: Router, state: &Arc<State>) -> Router {
    if !state.account_mail.is_configured() {
        return router;
    }
    router.layer(middleware::from_fn_with_state(Arc::clone(state), answer))
}

async fn answer(Shared(state): Shared<Arc<State>>, request: Request, next: Next) -> Response {
    let source = request
        .extensions()
        .get::<Visit>()
        .and_then(|visit| visit.client.address);
    let limits = Arc::clone(&state);
    let (response, notices) = AccountNotice::collect(next.run(request), move |user, change| {
        limits.account_mail.changes.count((user, change)).is_ok()
    })
    .await;
    for notice in notices {
        let work = send(Arc::clone(&state), notice, source);
        afterward(&state, &state.account_mail.notices, work).await;
    }
    response
}

async fn send(state: Arc<State>, notice: AccountNotice, source: Option<IpAddr>) {
    let code = notice.language(&state.archive).await.unwrap_or_else(|_| {
        tracing::warn!("cannot read the account language, sending the notice in English");
        None
    });
    let language = Language::choose(code.as_deref(), []);
    let topic = match notice.change {
        AccountChange::Address => Text::MailAddressChanged,
        AccountChange::Password => Text::MailPasswordChanged,
        AccountChange::Token => Text::MailTokenCreated,
        AccountChange::SecondFactorOff => Text::MailSecondFactorOff,
    };
    let event = language.plain_text(&topic);
    let address = match source {
        Some(ip) => ip.to_string(),
        None => language.plain_text(&Text::MailUnknownAddress),
    };
    let subject = format!("[{}] {event}", state.title().await);
    let body = Text::MailAccountChange {
        event,
        time: notice.at.strftime("%Y-%m-%d %H:%M:%S UTC").to_string(),
        address,
    };
    let mail = Mail::new(notice.email, subject, language.plain_text(&body));
    // Both the SMTP command and the reply can name the previous address.
    if let Err(error) = state.account_mail.mailer.send_without_logging(&mail).await {
        let reason = match error {
            Error::Sender(_) => "invalid sender",
            Error::Recipient(_) | Error::NoRecipient => "invalid recipient",
            Error::TwoEncryptions => "conflicting TLS settings",
            Error::Certificates { .. } => "cannot read trusted certificates",
            Error::Encryption(_) | Error::Defect(_) => "TLS failure",
            Error::Format(_) => "cannot format the message",
            Error::Silent { .. } | Error::Slow { .. } => "SMTP timeout",
            Error::Refused { .. } => "the mail server refused the message",
            Error::Failed { step, .. } if step == "the connection" => "cannot open the connection",
            Error::Failed { .. } => "SMTP failure",
        };
        tracing::warn!("account notice failed: {reason}");
    }
}
