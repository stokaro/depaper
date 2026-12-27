//! What the pages for accounts have in common: reading a form, and the answer
//! with one.

use axum::extract::Request;
use axum::http::header::SET_COOKIE;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::Problems;
use serde_json::Value;

use crate::address::Visit;
use crate::api::{Query, Values};
use crate::authentication::TOKEN_FIELD;
use crate::pages::{Field, FieldKind, Form, Page, server_problem};
use crate::random::random_text;
use crate::sign_in::{LARGEST_FORM, untrusted};
use crate::texts::Text;
use crate::{State, authentication};

/// The fields for a new password.
const PASSWORD: &str = "password1";
const REPEATED: &str = "password2";

/// A request to a page with a form.
pub(crate) struct Visitor {
    parts: Parts,
    pub visit: Visit,
    pub query: Query,
    form: Values,
    /// The browser sends the form. Otherwise it asks for the page.
    pub is_sending: bool,
}

/// What is wrong with a form, and the field that the user has to change.
pub(crate) struct Mistake {
    pub text: Text,
    /// Empty if no field is wrong.
    pub fields: &'static [&'static str],
}

impl Visitor {
    /// The error is the answer to a form that nobody can read.
    pub async fn read(state: &State, request: Request) -> Result<Self, Response> {
        let visit = state.visit(request.headers(), request.extensions());
        let is_sending = request.method() == Method::POST;
        let (parts, content) = request.into_parts();
        let form = match is_sending {
            true => Values::read_up_to(LARGEST_FORM, &parts.headers, content).await,
            false => Ok(Values::default()),
        };
        match form {
            Ok(form) => Ok(Self {
                query: Query::parse(parts.uri.query().unwrap_or_default()),
                visit,
                form,
                is_sending,
                parts,
            }),
            Err(failure) => Err(server_problem(state, &parts.headers, failure)),
        }
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// What the user has typed, or an empty text.
    pub fn field(&self, name: &str) -> &str {
        let value = self.form.get(name).and_then(Value::as_str);
        value.unwrap_or_default()
    }

    /// Nothing may change before this check of a form.
    pub fn check_origin(&self, state: &State) -> Result<(), Mistake> {
        let token = Some(self.field(TOKEN_FIELD));
        let result = authentication::check_origin(state, self.headers(), &self.visit, token);
        result.map_err(|reason| Mistake::of_no_field(untrusted(reason)))
    }

    /// The new password, if both fields have the same one.
    pub fn new_password(&self) -> Result<&str, Mistake> {
        let (password, repeated) = (self.field(PASSWORD), self.field(REPEATED));
        let fields: &[_] = match (password.is_empty(), repeated.is_empty()) {
            (false, false) if password == repeated => return Ok(password),
            (false, false) => {
                return Err(Mistake {
                    text: Text::PasswordsDiffer,
                    fields: &[PASSWORD, REPEATED],
                });
            }
            (true, true) => &[PASSWORD, REPEATED],
            (true, false) => &[PASSWORD],
            (false, true) => &[REPEATED],
        };
        let text = Text::NewPasswordMissing;
        Err(Mistake { text, fields })
    }

    /// The answer with a form, and with the cookie that belongs to it.
    pub async fn form_page(
        &self,
        state: &State,
        status: StatusCode,
        page: impl FnOnce(String) -> Page,
    ) -> Response {
        let token = state.cookies.csrf_token(self.headers());
        let Some(token) = token.map(str::to_owned).or_else(random_text) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let cookie = state.cookies.new_csrf_token(&token);
        let mut answer = page(token).answer(state, self.headers(), status).await;
        answer.headers_mut().append(SET_COOKIE, cookie);
        answer
    }

    /// A page without a form.
    pub async fn page(&self, state: &State, page: Page) -> Response {
        page.answer(state, self.headers(), StatusCode::OK).await
    }

    pub fn failed(&self, state: &State, error: depaper_core::Error) -> Response {
        server_problem(state, self.headers(), error.into())
    }
}

impl Mistake {
    pub fn of_no_field(text: Text) -> Self {
        Self { text, fields: &[] }
    }

    /// The first problem that the archive has found. The page shows one at a
    /// time.
    pub fn of_input(problems: Problems) -> Self {
        let first = problems.into_iter().next();
        first.map_or(Self::of_no_field(Text::FormNotReadable), |problem| Self {
            fields: match problem.field {
                "username" => &["username"],
                "email" => &["email"],
                "password" => &[PASSWORD],
                _ => &[],
            },
            text: problem.message,
        })
    }

    pub fn is_in(mistake: Option<&Self>, field: &str) -> bool {
        mistake.is_some_and(|mistake| mistake.fields.contains(&field))
    }
}

/// The two fields for a new password.
pub(crate) fn password_fields(mistake: Option<&Mistake>) -> [Field; 2] {
    [
        (PASSWORD, Text::Password, Some(Text::PasswordHint)),
        (REPEATED, Text::RepeatPassword, None),
    ]
    .map(|(name, label, hint)| Field {
        name,
        label,
        hint,
        kind: FieldKind::NewPassword,
        value: String::new(),
        is_wrong: Mistake::is_in(mistake, name),
    })
}

/// A form that stays on this server.
pub(crate) fn form(action: String, csrf_token: String, fields: Vec<Field>, button: Text) -> Form {
    Form {
        action,
        csrf_token,
        next: String::new(),
        leads_to: None,
        fields,
        button,
        cancel: None,
    }
}
