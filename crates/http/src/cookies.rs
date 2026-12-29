//! The cookies of the server. The names and attributes of the session, of the
//! CSRF token and of the language are a part of the contract.

use std::time::Duration;

use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use depaper_config::Proxy;
use jiff::{SignedDuration, Timestamp};

const SESSION: &str = "sessionid";
const CSRF: &str = "csrftoken";
const LANGUAGE: &str = "django_language";

/// The user has given the right password, and the code is missing.
const SECOND_STEP: &str = "depaper_second_step";

const PROVIDER: &str = "depaper_provider";
const REGISTER: &str = "depaper_provider_signup";

/// The link for a new password, without the start that every link has.
const NEW_PASSWORD: &str = "depaper_new_password";

/// Tells the web interface what has just happened. It shows one notice and
/// removes the cookie. The values are `signed-in` and `share-link-missing`.
const NOTICE: &str = "depaper_notice";

/// 52 weeks, for the CSRF token and the language.
const LONG_AGE: Duration = Duration::from_secs(52 * 7 * 24 * 60 * 60);

/// The interface needs some seconds to start.
const NOTICE_AGE: Duration = Duration::from_secs(60);

/// No code of a language is longer.
const LONGEST_LANGUAGE: usize = 35;

/// Shorter values are not from the server.
const SHORTEST_CSRF_TOKEN: usize = 32;

#[derive(Clone, Debug)]
pub(crate) struct Cookies {
    prefix: String,
    is_secure: bool,
}

impl Cookies {
    pub fn new(proxy: &Proxy) -> Self {
        Self {
            prefix: proxy.cookie_prefix.clone(),
            is_secure: proxy.cookie_secure,
        }
    }

    /// The key of the session that the browser sends.
    pub fn session<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{SESSION}", self.prefix))
    }

    /// Let the current request use the new session too. Discard every copy
    /// of the old session and CSRF cookies, including a second Cookie header.
    pub fn replace_session(&self, headers: &mut HeaderMap, key: &str) {
        let session = format!("{}{SESSION}", self.prefix);
        let csrf = format!("{}{CSRF}", self.prefix);
        let mut combined = format!("{session}={key}");
        for header in headers.get_all(COOKIE) {
            let Ok(header) = header.to_str() else {
                continue;
            };
            for pair in header.split(';') {
                if let Some((name, _)) = pair.split_once('=')
                    && name.trim() != session
                    && name.trim() != csrf
                {
                    combined.push_str("; ");
                    combined.push_str(pair.trim());
                }
            }
        }
        let value =
            HeaderValue::from_str(&combined).expect("a session key and existing cookie values");
        headers.insert(COOKIE, value);
    }

    pub fn csrf_token<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{CSRF}", self.prefix)).filter(|token| {
            // The token goes into a page.
            token.len() >= SHORTEST_CSRF_TOKEN
                && token.bytes().all(|one| one.is_ascii_alphanumeric())
        })
    }

    /// The language that the user has chosen before, for example `de-de`.
    pub fn language<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{LANGUAGE}", self.prefix))
    }

    /// Keeps the language that a user has saved for the pages without a user.
    /// Scripts of the interface read it, so it is not `HttpOnly`. An empty code
    /// removes the cookie, and something else than a code changes nothing.
    ///
    /// `base` is the path prefix of the server. This cookie belongs to it, as in
    /// the reference. A browser that still has its cookie would otherwise send
    /// both, and the old one first.
    pub fn new_language(&self, code: &str, base: &str) -> Option<HeaderValue> {
        let is_code = code.len() <= LONGEST_LANGUAGE
            && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let age = if code.is_empty() {
            Duration::ZERO
        } else {
            LONG_AGE
        };
        let path = if base.is_empty() { "/" } else { base };
        let code = code.to_ascii_lowercase();
        is_code.then(|| self.write_for(path, LANGUAGE, &code, Some(age), false))
    }

    /// The cookie for a browser that has none yet, or the one of another user.
    /// `code` is the language that the user of the request has saved. Without
    /// one, the browser keeps its cookie. A program with a token needs none.
    pub fn missing_language(
        &self,
        code: &str,
        base: &str,
        headers: &HeaderMap,
    ) -> Option<HeaderValue> {
        let known = self.language(headers);
        let is_known = known.is_some_and(|known| known.eq_ignore_ascii_case(code));
        if code.is_empty() || is_known || headers.contains_key(AUTHORIZATION) {
            return None;
        }
        self.new_language(code, base)
    }

    pub fn provider<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{PROVIDER}", self.prefix))
    }

    pub fn new_provider(&self, key: &str) -> HeaderValue {
        self.write(PROVIDER, key, Some(depaper_core::SECOND_STEP), true)
    }

    pub fn no_provider(&self) -> HeaderValue {
        self.write(PROVIDER, "", Some(Duration::ZERO), true)
    }

    pub fn provider_signup<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{REGISTER}", self.prefix))
    }

    pub fn set_provider_signup(&self, key: Option<&str>) -> HeaderValue {
        let age = if key.is_some() {
            depaper_core::SECOND_STEP
        } else {
            Duration::ZERO
        };
        self.write(REGISTER, key.unwrap_or_default(), Some(age), true)
    }

    /// The key of the sign-in that waits for a code.
    pub fn second_step<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{SECOND_STEP}", self.prefix))
    }

    pub fn new_second_step(&self, key: &str) -> HeaderValue {
        self.write(SECOND_STEP, key, Some(depaper_core::SECOND_STEP), true)
    }

    pub fn no_second_step(&self) -> HeaderValue {
        self.write(SECOND_STEP, "", Some(Duration::ZERO), true)
    }

    /// The link for a new password that the browser has opened.
    pub fn new_password<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        read(headers, &format!("{}{NEW_PASSWORD}", self.prefix))
    }

    /// `base` is the path prefix of the server. Only the page for the new
    /// password gets this cookie.
    pub fn keep_new_password(&self, link: &str, base: &str) -> HeaderValue {
        let path = format!("{base}{}", crate::new_password::LINK);
        let age = Some(depaper_core::NEW_PASSWORD_LINK);
        self.write_for(&path, NEW_PASSWORD, link, age, true)
    }

    pub fn no_new_password(&self, base: &str) -> HeaderValue {
        let path = format!("{base}{}", crate::new_password::LINK);
        self.write_for(&path, NEW_PASSWORD, "", Some(Duration::ZERO), true)
    }

    /// Lets the interface greet the user.
    pub fn signed_in(&self) -> HeaderValue {
        self.notice("signed-in")
    }

    /// Scripts read and remove it, so it is not `HttpOnly`.
    pub fn notice(&self, value: &str) -> HeaderValue {
        self.write(NOTICE, value, Some(NOTICE_AGE), false)
    }

    /// Without an age, the cookie ends with the browser.
    pub fn new_session(&self, key: &str, age: Option<Duration>) -> HeaderValue {
        self.write(SESSION, key, age, true)
    }

    /// Makes the browser forget the session.
    pub fn no_session(&self) -> HeaderValue {
        self.write(SESSION, "", Some(Duration::ZERO), false)
    }

    /// An attachment has no load event in the page. A form can ask for a
    /// receipt so the page knows when it can remove its hidden frame.
    pub fn download_started(&self, id: &str) -> Option<HeaderValue> {
        if id.len() != 32 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let name = format!("depaper_download_{id}");
        Some(self.write(&name, "", Some(Duration::ZERO), false))
    }

    /// Scripts of the interface read this one, so it is not `HttpOnly`.
    pub fn new_csrf_token(&self, token: &str) -> HeaderValue {
        self.write(CSRF, token, Some(LONG_AGE), false)
    }

    /// One session for the whole host, as in the reference. Two installations
    /// below different paths need different prefixes.
    fn write(
        &self,
        name: &str,
        value: &str,
        age: Option<Duration>,
        is_hidden: bool,
    ) -> HeaderValue {
        self.write_for("/", name, value, age, is_hidden)
    }

    fn write_for(
        &self,
        path: &str,
        name: &str,
        value: &str,
        age: Option<Duration>,
        is_hidden: bool,
    ) -> HeaderValue {
        let mut cookie = format!("{}{name}={value}", self.prefix);
        if let Some(age) = age {
            let end = if age.is_zero() {
                Timestamp::UNIX_EPOCH
            } else {
                let age = SignedDuration::try_from(age).unwrap_or(SignedDuration::MAX);
                Timestamp::now()
                    .saturating_add(age)
                    .unwrap_or(Timestamp::MAX)
            };
            let end = end.strftime("%a, %d %b %Y %H:%M:%S GMT");
            cookie += &format!("; Expires={end}; Max-Age={}", age.as_secs());
        }
        if is_hidden {
            cookie += "; HttpOnly";
        }
        cookie += &format!("; Path={path}; SameSite=Lax");
        if self.is_secure {
            cookie += "; Secure";
        }
        // The prefix has only letters that a cookie can have, and the rest is ours.
        HeaderValue::from_str(&cookie).unwrap_or(HeaderValue::from_static(""))
    }
}

fn read<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get_all(COOKIE).iter();
    let mut cookies = cookies
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| cookie.split_once('='));
    let (_, value) = cookies.find(|(given, _)| given.trim() == name)?;
    Some(value.trim().trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_change_names_and_flags() {
        let cookies = |prefix: &str, is_secure| Cookies {
            prefix: prefix.into(),
            is_secure,
        };
        let plain = cookies("", false);
        assert_eq!(
            plain.new_session("k", None),
            "sessionid=k; HttpOnly; Path=/; SameSite=Lax"
        );
        assert_eq!(
            plain.no_session(),
            "sessionid=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; Path=/; SameSite=Lax"
        );
        let secure = cookies("a_", true);
        let session = secure.new_session("k", Some(Duration::from_secs(60)));
        let session = session.to_str().unwrap();
        assert!(session.starts_with("a_sessionid=k; Expires="), "{session}");
        assert!(session.ends_with(" GMT; Max-Age=60; HttpOnly; Path=/; SameSite=Lax; Secure"));
        let forever = plain.new_session("k", Some(Duration::MAX));
        assert!(
            forever
                .to_str()
                .unwrap()
                .contains("Expires=Thu, 30 Dec 9999")
        );
        for cookie in [secure.no_session(), secure.new_csrf_token("t")] {
            let cookie = cookie.to_str().unwrap();
            assert!(
                cookie.starts_with("a_") && cookie.ends_with("; Secure"),
                "{cookie}"
            );
            assert!(!cookie.contains("HttpOnly"));
        }

        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("x=1; a_sessionid=one"));
        headers.append(
            COOKIE,
            HeaderValue::from_static("sessionid=\"two\"; csrftoken=<b>"),
        );
        assert_eq!(secure.session(&headers), Some("one"));
        assert_eq!(plain.session(&headers), Some("two"));
        assert_eq!(plain.csrf_token(&headers), None);
    }
}
