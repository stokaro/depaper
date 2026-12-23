//! The few pages that the server writes itself. They work without scripts and
//! without the files of the web interface.

use std::fmt::Write;

use axum::http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::State;
use crate::api::Failure;
use crate::random::random_text;

const TOKENS: &str = include_str!("../../../web/src/styles/tokens.css");
const STYLE: &str = include_str!("page.css");

/// Nobody may keep a page with a token or a user name.
pub(crate) const NOT_STORED: &str = "max-age=0, no-cache, no-store, must-revalidate, private";

/// The content of a page below the name of the installation.
#[derive(Default)]
pub(crate) struct Page {
    pub heading: &'static str,
    /// Something that the user has to know, such as a wrong password.
    pub alarm: Option<String>,
    pub notes: Vec<String>,
    pub form: Option<Form>,
    /// A link below the text: its address and its text.
    pub link: Option<(String, &'static str)>,
}

pub(crate) struct Form {
    pub action: String,
    pub csrf_token: String,
    pub next: String,
    pub username: String,
    /// The browser follows `next` to this address of another server.
    pub leads_to: Option<String>,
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
    pub async fn answer(self, state: &State, status: StatusCode) -> Response {
        let appearance = state.archive.appearance().await.unwrap_or_else(|error| {
            tracing::error!(%error, "the title and the logo cannot be read");
            Default::default()
        });
        let title = appearance.title.as_ref();
        let title = title.or(state.settings.app_title.as_ref());
        let title = title.map_or("Depaper", String::as_str);
        let logo = state.logo(appearance.logo.as_deref());
        let logo = logo.map(|logo| with_base(state.base(), logo));
        let Some(nonce) = random_text() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let form_action = match self.form.as_ref().and_then(|form| form.leads_to.as_ref()) {
            Some(other) => format!("'self' {other}"),
            None => "'self'".into(),
        };
        let policy = format!(
            "default-src 'none'; style-src 'nonce-{nonce}'; img-src 'self'; \
             form-action {form_action}; base-uri 'none'; frame-ancestors 'self'"
        );
        let page = self.html(title, logo.as_deref(), state.base(), &nonce);
        let mut answer = html(status, &policy, page);
        let headers = answer.headers_mut();
        headers.insert(CACHE_CONTROL, HeaderValue::from_static(NOT_STORED));
        answer
    }

    fn html(&self, title: &str, logo: Option<&str>, base: &str, nonce: &str) -> String {
        let (title, heading) = (escape(title), self.heading);
        let mut html = format!(
            r#"<!doctype html>
<html lang="en">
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
      <p class="name">{title}</p>
"#
        );
        let mut line = |text: std::fmt::Arguments<'_>| {
            // Writing into a text cannot fail.
            let _ = writeln!(html, "      {text}");
        };
        if let Some(logo) = logo {
            line(format_args!(
                r#"<img class="logo" src="{}" alt="" />"#,
                escape(logo)
            ));
        }
        line(format_args!("<h1>{heading}</h1>"));
        if let Some(alarm) = &self.alarm {
            let alarm = escape(alarm);
            line(format_args!(
                r#"<p class="alarm" id="alarm" role="alert">{alarm}</p>"#
            ));
        }
        for note in &self.notes {
            line(format_args!(r#"<p class="note">{}</p>"#, escape(note)));
        }
        if let Some(form) = &self.form {
            let described = match self.alarm {
                Some(_) => r#" aria-describedby="alarm""#,
                None => "",
            };
            let (action, token) = (escape(&form.action), escape(&form.csrf_token));
            let (next, username) = (escape(&form.next), escape(&form.username));
            // After a wrong password, only the password is missing.
            let (name_focus, password_focus) = match form.username.is_empty() {
                true => (" autofocus", ""),
                false => ("", " autofocus"),
            };
            for text in [
                format!(r#"<form method="post" action="{action}">"#),
                format!(r#"  <input type="hidden" name="csrfmiddlewaretoken" value="{token}" />"#),
                format!(r#"  <input type="hidden" name="next" value="{next}" />"#),
                r#"  <label for="login">User name</label>"#.into(),
                format!(
                    r#"  <input id="login" name="login" value="{username}" required autocomplete="username" autocapitalize="none" spellcheck="false"{described}{name_focus} />"#
                ),
                r#"  <label for="password">Password</label>"#.into(),
                format!(
                    r#"  <input id="password" name="password" type="password" required autocomplete="current-password"{described}{password_focus} />"#
                ),
                r#"  <button type="submit">Sign in</button>"#.into(),
                "</form>".into(),
            ] {
                line(format_args!("{text}"));
            }
        }
        if let Some((address, text)) = &self.link {
            line(format_args!(
                r#"<p><a href="{}">{text}</a></p>"#,
                escape(address)
            ));
        }
        html.push_str("    </main>\n  </body>\n</html>\n");
        html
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

/// The answer to a browser that gets no page. A person reads it, so it is not
/// the JSON of the API.
pub(crate) fn server_problem(failure: Failure) -> Response {
    let is_text = |text: &str| (StatusCode::OK, text.to_owned()).into_response();
    let text = match &failure {
        Failure::Refused(_, text) => is_text(text),
        Failure::Broken(_) => is_text("The server has a problem. Its log has the reason."),
        _ => is_text("This request is not correct."),
    };
    // The status, the other headers and the line in the log stay the same.
    let (mut parts, _) = failure.into_response().into_parts();
    let (text_parts, text) = text.into_parts();
    parts.headers.remove(CONTENT_LENGTH);
    parts.headers.extend(text_parts.headers);
    Response::from_parts(parts, text)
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
