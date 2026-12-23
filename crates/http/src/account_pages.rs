//! The addresses of #59 that explain something and have no form. They exist so
//! that a bookmark, a link in an old mail or an identity provider does not end
//! at a bare error.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use axum::routing::any;

use crate::State;
use crate::pages::{Page, server_problem};
use crate::sign_in::{self, only};
use crate::texts::Text;

pub(crate) const INACTIVE: &str = "/accounts/account_inactive/";

#[derive(Clone, Copy)]
enum Topic {
    Inactive,
    SignUp,
    NewPassword,
    OtherService,
    OtherServiceCanceled,
    OtherServiceFailed,
}

/// The part of `/accounts/` that each topic answers.
const ADDRESSES: [(&str, Topic); 8] = [
    (INACTIVE, Topic::Inactive),
    // #75 brings the form, and #77 the other services.
    ("/accounts/signup/", Topic::SignUp),
    ("/accounts/password/reset/", Topic::NewPassword),
    ("/accounts/password/reset/{*rest}", Topic::NewPassword),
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
    if ![Method::GET, Method::HEAD, Method::POST].contains(request.method()) {
        return only("GET, POST, HEAD, OPTIONS", request.method());
    }
    let headers = request.headers();
    let (heading, reason) = match topic {
        Topic::Inactive => (Text::Inactive, Text::InactiveReason),
        // Nobody can ask an administrator if there is none.
        Topic::SignUp => match state.archive.is_new().await {
            Ok(true) => (Text::SignUp, Text::NoAccountYet),
            Ok(false) => (Text::SignUp, Text::SignUpClosed),
            Err(error) => return server_problem(state, headers, error.into()),
        },
        Topic::NewPassword => (Text::NewPassword, Text::NewPasswordClosed),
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
    let page = Page {
        lead: Some(reason),
        links: vec![(sign_in::start(state), link)],
        ..Page::new(heading)
    };
    page.answer(state, headers, status).await
}
