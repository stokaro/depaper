//! Keeps error traces of the reference out. An error trace has lines of the
//! source of a program, and nobody who works on Depaper may see the source of
//! the reference. So a trace is removed when an answer arrives, before
//! anything is written, compared or shown.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::rules::RawAnswer;

/// Stands for the text of a field that is known to hold a trace.
const KNOWN: &str = "<error trace>";

/// Stands for any other text with a trace in it. No recording may have it.
const UNEXPECTED: &str = "<unexpected error trace>";

static TRACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)traceback \(most recent|\bfile \\?"[^"]*", line \d+|<unexpected error trace>"#,
    )
    .expect("the pattern is valid")
});

/// Removes traces from an answer. An answer with the status 500 or higher
/// loses its body, because it can be a page for the developers of the server.
pub fn remove(mut answer: RawAnswer) -> RawAnswer {
    if answer.status >= 500 {
        answer.body.clear();
        return answer;
    }
    if let Some(mut body) = answer.json() {
        if remove_from(&mut body) {
            answer.body = body.to_string().into_bytes();
        }
    } else if TRACE.is_match(&String::from_utf8_lossy(&answer.body)) {
        answer.body = UNEXPECTED.into();
    }
    answer
}

/// The same for a value. Returns whether it changed something.
pub fn remove_from(value: &mut Value) -> bool {
    match value {
        Value::Object(fields) => {
            let mut changed = false;
            for (key, value) in fields {
                let is_empty = value.is_null() || value == "";
                // The record of a mail has the reason of a failure and its trace in
                // one text.
                let is_reason = key == "error" && value.as_str().is_some_and(is_in);
                if key == "traceback" && !is_empty || is_reason {
                    *value = KNOWN.into();
                    changed = true;
                } else {
                    changed |= remove_from(value);
                }
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= remove_from(item);
            }
            changed
        }
        Value::String(text) if TRACE.is_match(text) => {
            *text = UNEXPECTED.into();
            true
        }
        _ => false,
    }
}

/// Whether a text holds a trace. `text` can be a whole recording as JSON.
pub fn is_in(text: &str) -> bool {
    TRACE.is_match(text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const EXAMPLE: &str = "Traceback (most recent call last):\n  File \"/x/y.py\", line 5, in z\n";

    fn answer(status: u16, kind: &str, body: &str) -> RawAnswer {
        remove(RawAnswer {
            status,
            headers: vec![("content-type".into(), kind.into())],
            body: body.into(),
        })
    }

    #[test]
    fn a_traceback_loses_its_text_but_not_its_kind() {
        let body = json!([{"a": {"traceback": "secret"}}, {"traceback": null}, {"traceback": ""}]);
        let clean = answer(200, "application/json", &body.to_string());
        assert_eq!(
            clean.json().unwrap(),
            json!([{"a": {"traceback": "<error trace>"}}, {"traceback": null}, {"traceback": ""}])
        );
    }

    /// `error` in `/api/processed_mail/`. Without a trace, it is a text like others.
    #[test]
    fn the_error_of_a_mail_loses_its_trace() {
        let body = json!({"results": [
            {"status": "FAILED", "error": format!("It failed. {EXAMPLE}")},
            {"status": "FAILED", "error": "It failed."},
            {"status": "SUCCESS", "error": null},
        ]});
        let clean = answer(200, "application/json", &body.to_string());
        let errors = ["<error trace>".into(), "It failed.".into(), Value::Null];
        for (number, error) in errors.into_iter().enumerate() {
            assert_eq!(clean.json().unwrap()["results"][number]["error"], error);
        }
        assert!(!is_in(&String::from_utf8(clean.body).unwrap()));
    }

    #[test]
    fn a_trace_in_another_text_is_removed_and_can_be_refused() {
        let body = json!({"message": format!("It failed. {EXAMPLE}")}).to_string();
        for clean in [
            answer(200, "application/json", &body),
            answer(400, "text/html", EXAMPLE),
            answer(200, "text/plain", "in File \"a.py\", line 7"),
        ] {
            let text = String::from_utf8(clean.body).unwrap();
            assert!(!text.contains(".py"), "{text}");
            assert!(is_in(&text), "{text}");
        }
        assert!(is_in(&body), "a trace in JSON has escaped quotes");
        assert!(!is_in("{\"traceback\": \"<error trace>\"}"));
    }

    #[test]
    fn a_server_error_keeps_only_status_and_headers() {
        let clean = answer(500, "text/html", "<h1>x</h1>");
        assert_eq!((clean.status, clean.headers.len()), (500, 1));
        assert!(clean.body.is_empty());
    }

    #[test]
    fn other_answers_stay_as_they_are() {
        let body = r#"{"b": 1.50, "a": "The file \"x\" has 7 lines"}"#;
        assert_eq!(answer(200, "application/json", body).body, body.as_bytes());
    }
}
