//! Secrets that the server encrypts at its next start.

use serde_json::Value;

/// The takeover has no key to encrypt a secret, so the next start of the server
/// does it. This beginning says that the rest is clear text, also for a password
/// that itself begins like an encrypted one. `secret.rs` in the crate
/// `depaper-core` reads it.
pub fn in_clear(secret: &str) -> String {
    format!("clear:{secret}")
}

/// The same for each value in a list or an object of JSON, such as the passwords and the
/// headers of a workflow. The names stay readable. The text behind the beginning is JSON
/// again, because a value can also be a number.
pub fn values_in_clear(json: &str) -> String {
    // The old database has only JSON here. Another text would be a secret as a whole.
    let mut value = serde_json::from_str(json).unwrap_or_else(|_| Value::from(json));
    mark(&mut value);
    value.to_string()
}

fn mark(value: &mut Value) {
    match value {
        Value::Null => {}
        Value::Array(items) => items.iter_mut().for_each(mark),
        Value::Object(object) => object.values_mut().for_each(mark),
        secret => *secret = in_clear(&secret.to_string()).into(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_value_gets_the_mark() {
        for (old, new) in [
            (
                json!(["a \"b\"", "clear:c"]),
                json!([r#"clear:"a \"b\"""#, r#"clear:"clear:c""#]),
            ),
            (
                json!({ "X-Key": "ü", "X-Number": 5, "X": null }),
                json!({ "X-Key": r#"clear:"ü""#, "X-Number": "clear:5", "X": null }),
            ),
            (json!([]), json!([])),
            (json!(null), json!(null)),
            (json!("one"), json!(r#"clear:"one""#)),
        ] {
            let marked = values_in_clear(&old.to_string());
            assert_eq!(serde_json::from_str::<Value>(&marked).unwrap(), new);
        }
        assert_eq!(values_in_clear("no JSON"), r#""clear:\"no JSON\"""#);
    }
}
