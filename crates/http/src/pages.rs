//! The few pages that the server writes itself. They work without scripts and
//! without the files of the web interface. `depaper-texts` has their texts. The
//! only script adds a button to a field for a password that shows the text.

use axum::http::header::{
    CACHE_CONTROL, CONTENT_LANGUAGE, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, VARY,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::Appearance;

use crate::State;
use crate::api::Failure;
use crate::random::random_text;
use crate::sign_in;
use crate::texts::{self, Language, Text};
use crate::web;

const TOKENS: &str = include_str!("../../../web/src/styles/tokens.css");
const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");

/// The same eye as in the interface.
const EYE: &str = r#"<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 8C3 5 5.25 3.5 8 3.5S13 5 14.5 8C13 11 10.75 12.5 8 12.5S3 11 1.5 8zM8 9.75a1.75 1.75 0 1 0 0-3.5 1.75 1.75 0 0 0 0 3.5z" /></svg>"#;

/// Nobody may keep a page with a token or a user name.
const NOT_STORED: &str = "max-age=0, no-cache, no-store, must-revalidate, private";

/// Keeps an answer out of every cache. A page of this module has the header
/// already, but a redirect that starts a session does not.
pub(crate) fn not_stored(mut answer: Response) -> Response {
    let not_stored = HeaderValue::from_static(NOT_STORED);
    answer.headers_mut().insert(CACHE_CONTROL, not_stored);
    answer
}

/// The content of a page below the name or the logo of the installation. The
/// parts are in the order of the page.
pub(crate) struct Page {
    pub heading: Text,
    /// Says what to do, or why there is no form.
    pub lead: Option<Text>,
    /// What has happened before, such as the sign-out.
    pub notes: Vec<Text>,
    /// Something that the user has to know, such as a wrong password.
    pub alarm: Option<Text>,
    pub form: Option<Form>,
    /// Each configured sign-in service has its own form and destination.
    pub providers: Vec<Form>,
    /// Links below the rest: an address and a text for each.
    pub links: Vec<(String, Text)>,
}

pub(crate) struct Form {
    pub action: String,
    pub csrf_token: String,
    /// Where the browser goes at the end.
    pub next: String,
    /// The browser follows `next` to this address of another server.
    pub leads_to: Option<String>,
    pub fields: Vec<Field>,
    pub button: Text,
    /// A second button. It sends the field `cancel`.
    pub cancel: Option<Text>,
}

pub(crate) struct Field {
    /// The name in the form.
    pub name: &'static str,
    pub label: Text,
    /// A sentence below the field.
    pub hint: Option<Text>,
    pub kind: FieldKind,
    /// What is in the field already. A password or a code never comes back.
    pub value: String,
    pub is_wrong: bool,
}

/// Tells password managers and phones what a field is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldKind {
    UserName,
    CurrentPassword,
    /// A password manager offers to make one.
    NewPassword,
    MailAddress {
        is_optional: bool,
    },
    /// A code of an app or a recovery code. Both have only digits, but a user
    /// can type a space between them.
    Code,
}

impl FieldKind {
    fn attributes(self) -> &'static str {
        match self {
            Self::UserName => r#"autocomplete="username" autocapitalize="none" spellcheck="false""#,
            // Shown as a usual text, a browser could send it to a server that
            // checks the spelling.
            Self::CurrentPassword => {
                r#"type="password" autocomplete="current-password" autocapitalize="none" spellcheck="false""#
            }
            Self::NewPassword => {
                r#"type="password" autocomplete="new-password" autocapitalize="none" spellcheck="false""#
            }
            Self::MailAddress { .. } => {
                r#"type="email" autocomplete="email" autocapitalize="none" spellcheck="false""#
            }
            Self::Code => {
                r#"inputmode="numeric" autocomplete="one-time-code" autocapitalize="none" spellcheck="false""#
            }
        }
    }
}

impl Field {
    /// The name of the button that shows the typed text. Only a password has one.
    fn show(&self) -> Option<Text> {
        let is_password = matches!(
            self.kind,
            FieldKind::CurrentPassword | FieldKind::NewPassword
        );
        // Two buttons on one page need two names.
        let is_repeated = matches!(self.label, Text::RepeatPassword);
        is_password.then_some(match is_repeated {
            true => Text::ShowRepeatedPassword,
            false => Text::ShowPassword,
        })
    }
}

impl Form {
    fn has_password(&self) -> bool {
        self.fields.iter().any(|field| field.show().is_some())
    }

    /// The field that the user has to fill in first: a wrong one before the
    /// others, and an empty one before one with a value.
    fn first(&self) -> Option<&'static str> {
        let fields = self.fields.iter();
        let first = fields.min_by_key(|field| (!field.is_wrong, !field.value.is_empty()));
        first.map(|field| field.name)
    }
}

pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            character => escaped.push(character),
        }
    }
    escaped
}

pub(crate) fn html(status: StatusCode, policy: &str, page: String) -> Response {
    let mut answer = (status, page).into_response();
    let headers = answer.headers_mut();
    let content_type = HeaderValue::from_static("text/html; charset=utf-8");
    headers.insert(CONTENT_TYPE, content_type);
    if let Ok(policy) = HeaderValue::from_str(policy) {
        headers.insert(CONTENT_SECURITY_POLICY, policy);
    }
    answer
}

impl Page {
    pub fn new(heading: Text) -> Self {
        Self {
            heading,
            lead: None,
            notes: Vec::new(),
            alarm: None,
            form: None,
            providers: Vec::new(),
            links: Vec::new(),
        }
    }

    /// The page in the language of the browser that sent these headers.
    pub async fn answer(self, state: &State, headers: &HeaderMap, status: StatusCode) -> Response {
        let appearance = state.archive.appearance().await.unwrap_or_else(|error| {
            tracing::error!(%error, "the title and the logo cannot be read");
            Default::default()
        });
        // A name without its file would be the sign for a broken picture.
        let logo = match web::logo_file(state, &appearance).await {
            Some(_) => state.logo(appearance.logo.as_deref()),
            None => None,
        };
        self.answer_as(state, headers, status, &appearance, logo)
    }

    fn answer_as(
        self,
        state: &State,
        headers: &HeaderMap,
        status: StatusCode,
        appearance: &Appearance,
        logo: Option<String>,
    ) -> Response {
        let title = state.title_of(appearance);
        let logo = logo.map(|logo| with_base(state.base(), logo));
        let Some(nonce) = random_text() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut form_action = match self.form.as_ref().and_then(|form| form.leads_to.as_ref()) {
            Some(other) => format!("'self' {other}"),
            None => "'self'".into(),
        };
        for origin in self
            .providers
            .iter()
            .filter_map(|form| form.leads_to.as_deref())
        {
            form_action.push(' ');
            form_action.push_str(origin);
        }
        let script = match self.form.as_ref().is_some_and(Form::has_password) {
            true => format!("script-src 'nonce-{nonce}'; "),
            false => String::new(),
        };
        let policy = format!(
            "default-src 'none'; {script}style-src 'nonce-{nonce}'; img-src 'self'; \
             form-action {form_action}; base-uri 'none'; frame-ancestors 'self'"
        );
        let language = texts::language(&state.cookies, headers);
        let page = self.html(language, title, logo.as_deref(), state.base(), &nonce);
        let mut answer = html(status, &policy, page);
        let headers = answer.headers_mut();
        for (name, value) in [
            (CACHE_CONTROL, NOT_STORED),
            (CONTENT_LANGUAGE, language.code),
            (VARY, "Accept-Language, Cookie"),
        ] {
            headers.insert(name, HeaderValue::from_static(value));
        }
        answer
    }

    fn html(
        &self,
        language: &Language,
        title: &str,
        logo: Option<&str>,
        base: &str,
        nonce: &str,
    ) -> String {
        let text = |text: &Text| escape(&language.text(text));
        let (title, heading) = (escape(title), text(&self.heading));
        let Language {
            code, direction, ..
        } = language;
        let name = match logo {
            Some(logo) => {
                let logo = escape(logo);
                format!(r#"<img class="logo" src="{logo}" alt="{title}" />"#)
            }
            None => format!(r#"<p class="name">{title}</p>"#),
        };
        let mut html = format!(
            r#"<!doctype html>
<html lang="{code}" dir="{direction}">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta name="robots" content="noindex" />
    <title>{heading} · {title}</title>
    <link rel="icon" href="{base}/icon.svg" type="image/svg+xml" />
    <style nonce="{nonce}">
{TOKENS}{STYLE}    </style>
  </head>
  <body>
    <main>
      {name}
      <h1>{heading}</h1>
"#
        );
        let mut line = |text: String| {
            html.push_str(&text);
            html.push('\n');
        };
        if let Some(lead) = &self.lead {
            line(format!("      <p>{}</p>", text(lead)));
        }
        if !self.notes.is_empty() {
            line(r#"      <div id="notes">"#.into());
            for note in &self.notes {
                line(format!(r#"        <p class="note">{}</p>"#, text(note)));
            }
            line("      </div>".into());
        }
        if let Some(alarm) = &self.alarm {
            let alarm = text(alarm);
            line(format!(
                r#"      <p class="alarm" id="alarm" role="alert">{alarm}</p>"#
            ));
        }
        if let Some(form) = &self.form {
            line(self.form_html(form, language));
        }
        for provider in &self.providers {
            line(self.form_html(provider, language));
        }
        if !self.links.is_empty() {
            line(r#"      <p class="links">"#.into());
            for (address, name) in &self.links {
                let (address, name) = (escape(address), text(name));
                line(format!(r#"        <a href="{address}">{name}</a>"#));
            }
            line("      </p>".into());
        }
        html.push_str("    </main>\n");
        if self.form.as_ref().is_some_and(Form::has_password) {
            html += &format!("    <script nonce=\"{nonce}\">\n{SCRIPT}    </script>\n");
        }
        html.push_str("  </body>\n</html>\n");
        html
    }

    fn form_html(&self, form: &Form, language: &Language) -> String {
        let text = |text: &Text| escape(&language.text(text));
        let action = escape(&form.action);
        let mut html = format!("      <form method=\"post\" action=\"{action}\">\n");
        for (name, value) in [
            ("csrfmiddlewaretoken", &form.csrf_token),
            ("next", &form.next),
        ] {
            let value = escape(value);
            html +=
                &format!("        <input type=\"hidden\" name=\"{name}\" value=\"{value}\" />\n");
        }
        let first = form.first();
        for field in &form.fields {
            html += &self.field_html(field, first == Some(field.name), language);
        }
        // The first button is the one that the Enter key presses.
        let button = text(&form.button);
        html += &format!("        <button type=\"submit\">{button}</button>\n");
        if let Some(cancel) = &form.cancel {
            let cancel = text(cancel);
            html += &format!(
                "        <button class=\"second\" type=\"submit\" name=\"cancel\" value=\"1\" \
                 formnovalidate>{cancel}</button>\n"
            );
        }
        html + "      </form>"
    }

    fn field_html(&self, field: &Field, has_focus: bool, language: &Language) -> String {
        let text = |text: &Text| escape(&language.text(text));
        let (name, label) = (field.name, text(&field.label));
        let hint = field.hint.as_ref().map(|hint| {
            format!(
                "        <p class=\"hint\" id=\"{name}-hint\">{}</p>\n",
                text(hint)
            )
        });
        // The focus goes to the field at once, so a screen reader would not read
        // what stands above it.
        let hint_id = format!("{name}-hint");
        let descriptions: Vec<&str> = [
            ("notes", has_focus && !self.notes.is_empty()),
            (
                "alarm",
                (has_focus || field.is_wrong) && self.alarm.is_some(),
            ),
            (&hint_id, hint.is_some()),
        ]
        .into_iter()
        .filter_map(|(id, is_there)| is_there.then_some(id))
        .collect();
        let mut attributes = format!(
            r#"id="{name}" name="{name}" value="{}" {}"#,
            escape(&field.value),
            field.kind.attributes()
        );
        if !descriptions.is_empty() {
            attributes += &format!(r#" aria-describedby="{}""#, descriptions.join(" "));
        }
        let is_optional = matches!(field.kind, FieldKind::MailAddress { is_optional: true });
        for (attribute, is_there) in [
            (" required", !is_optional),
            (r#" aria-invalid="true""#, field.is_wrong),
            (" autofocus", has_focus),
        ] {
            if is_there {
                attributes += attribute;
            }
        }
        let input = match field.show() {
            Some(show) => format!(
                "<div class=\"secret\"><input {attributes} /><button class=\"show\" type=\"button\" \
                 aria-controls=\"{name}\" aria-pressed=\"false\" aria-label=\"{}\" hidden>{EYE}</button></div>",
                text(&show)
            ),
            None => format!("<input {attributes} />"),
        };
        format!(
            "        <label for=\"{name}\">{label}</label>\n        {input}\n{}",
            hint.unwrap_or_default()
        )
    }
}

fn with_base(base: &str, address: String) -> String {
    let is_complete = |rest: &str| rest.starts_with('/');
    let has_base = address.strip_prefix(base).is_some_and(is_complete);
    match address.starts_with('/') && (base.is_empty() || !has_base) {
        true => format!("{base}{address}"),
        false => address,
    }
}

/// The answer to a browser when something went wrong. A person reads it, so it
/// is not the JSON of the API.
pub(crate) fn server_problem(state: &State, headers: &HeaderMap, failure: Failure) -> Response {
    let reason = match &failure {
        Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::PasswordsBusy) => Text::ServerBusy,
        Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::DatabaseAway) => Text::DatabaseAway,
        Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, _) => Text::ServerOverloaded,
        Failure::Broken(_)
        | Failure::Refused(
            StatusCode::INSUFFICIENT_STORAGE | StatusCode::INTERNAL_SERVER_ERROR,
            _,
        ) => Text::ServerBroken,
        _ => Text::FormNotReadable,
    };
    // The status, the other headers and the line in the log stay the same.
    let (mut parts, _) = failure.into_response().into_parts();
    let page = Page {
        lead: Some(reason),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(Text::Problem)
    };
    // The database can be the reason, so the page does not ask it for the title and the logo.
    let page = page.answer_as(state, headers, parts.status, &Appearance::default(), None);
    let (page_parts, page) = page.into_parts();
    texts::forget(&mut parts.extensions);
    parts.headers.remove(CONTENT_LENGTH);
    parts.headers.extend(page_parts.headers);
    Response::from_parts(parts, page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_the_server_gets_the_base_path_once() {
        for (base, address, expected) in [
            ("", "/logo/a.png", "/logo/a.png"),
            ("/paperless", "/logo/a.png", "/paperless/logo/a.png"),
            (
                "/paperless",
                "/paperless/logo/a.png",
                "/paperless/logo/a.png",
            ),
            ("/logo", "/logox/a.png", "/logo/logox/a.png"),
            ("/paperless", "https://a.test/a.png", "https://a.test/a.png"),
        ] {
            assert_eq!(with_base(base, address.into()), expected);
        }
    }
}
