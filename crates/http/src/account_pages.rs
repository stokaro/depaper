//! The addresses of #59 that explain something and have no form. They exist so
//! that a bookmark or an identity provider does not end at a bare error.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::any;

use crate::State;
use crate::pages::Page;
use crate::sign_in::{self, page_methods};
use crate::texts::Text;

pub(crate) const INACTIVE: &str = "/accounts/account_inactive/";

#[derive(Clone, Copy)]
enum Topic {
    Inactive,
    OtherService,
    OtherServiceCanceled,
    OtherServiceFailed,
}

/// The part of `/accounts/` that each topic answers.
const ADDRESSES: [(&str, Topic); 5] = [
    (INACTIVE, Topic::Inactive),
    ("/accounts/3rdparty/", Topic::OtherService),
    ("/accounts/3rdparty/{*rest}", Topic::OtherService),
    (
        "/accounts/3rdparty/login/cancelled/",
        Topic::OtherServiceCanceled,
    ),
    ("/accounts/3rdparty/login/error/", Topic::OtherServiceFailed),
];

pub(crate) fn router(state: &Arc<State>) -> Router {
    ADDRESSES
        .into_iter()
        .fold(Router::new(), |router, (path, topic)| {
            let state = Arc::clone(state);
            let answer = move |request| async move { explain(&state, topic, request).await };
            router.route(path, any(answer))
        })
}

/// A form that somebody sends here gets the same page, and changes nothing.
async fn explain(state: &State, topic: Topic, request: Request) -> Response {
    if let Some(refusal) = page_methods(request.method()) {
        return refusal;
    }
    let headers = request.headers();
    let (heading, reason) = match topic {
        Topic::Inactive => (Text::Inactive, Text::InactiveReason),
        Topic::OtherService => (Text::OtherService, Text::OtherServiceOff),
        Topic::OtherServiceCanceled => (Text::OtherService, Text::OtherServiceCanceled),
        Topic::OtherServiceFailed => (Text::OtherService, Text::OtherServiceFailed),
    };
    let (status, link) = match topic {
        Topic::Inactive => (StatusCode::OK, Text::OtherAccount),
        // The status of the reference.
        Topic::OtherServiceFailed => (StatusCode::UNAUTHORIZED, Text::ToSignIn),
        _ => (StatusCode::OK, Text::ToSignIn),
    };
    let mut address = sign_in::start(state);
    if state.settings.sign_in.redirect_to_provider && !state.settings.sign_in.providers.is_empty() {
        // A canceled visit must not send the person to the same service again.
        address.push_str("?loggedout=1");
    }
    let page = Page {
        lead: Some(reason),
        links: vec![(address, link)],
        ..Page::new(heading)
    };
    page.answer(state, headers, status).await
}
