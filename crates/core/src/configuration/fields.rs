//! The settings of the application configuration, and which values they take.

use depaper_processing::{Languages, MOST_DPI, UserArguments};
use depaper_texts::Text;
use serde_json::{Value, json};
use url::Url;

/// What the value of a setting is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// One of these texts.
    Choice(&'static [&'static str]),
    /// A whole number from 1.
    Count {
        last: i64,
    },
    Decimal {
        from: i64,
    },
    Boolean,
    Words {
        longest: usize,
    },
    /// An address with `http` or `https`.
    Address,
    /// A text that nobody can read again.
    Secret,
    /// A text with a JSON object: more options for the text recognition.
    Arguments,
    /// A text with a JSON object that has only texts.
    Mapping,
    Logo,
}

use Form::{Address, Arguments, Boolean, Choice, Count, Decimal, Logo, Mapping, Secret, Words};

pub const LANGUAGE: &str = "language";
pub const LOGO: &str = "app_logo";

/// All settings, in the order of the API.
pub const CONFIGURATION: [(&str, Form); 45] = [
    ("user_args", Arguments),
    ("barcode_tag_mapping", Mapping),
    ("llm_embedding_api_key", Secret),
    ("llm_api_key", Secret),
    ("remote_ocr_api_key", Secret),
    (
        "output_type",
        Choice(&["pdf", "pdfa", "pdfa-1", "pdfa-2", "pdfa-3"]),
    ),
    ("pages", COUNT),
    (LANGUAGE, Words { longest: 32 }),
    ("mode", Choice(&["auto", "force", "redo", "off"])),
    (
        "archive_file_generation",
        Choice(&["auto", "always", "never"]),
    ),
    (
        "image_dpi",
        Count {
            last: MOST_DPI as i64,
        },
    ),
    ("unpaper_clean", Choice(&["clean", "clean-final", "none"])),
    ("deskew", Boolean),
    ("rotate_pages", Boolean),
    ("rotate_pages_threshold", Decimal { from: 0 }),
    ("max_image_pixels", Decimal { from: 0 }),
    (
        "color_conversion_strategy",
        Choice(&[
            "LeaveColorUnchanged",
            "RGB",
            "UseDeviceIndependentColor",
            "Gray",
            "CMYK",
        ]),
    ),
    ("app_title", Words { longest: 48 }),
    (LOGO, Logo),
    ("barcodes_enabled", Boolean),
    ("barcode_enable_tiff_support", Boolean),
    ("barcode_string", Words { longest: 32 }),
    ("barcode_retain_split_pages", Boolean),
    ("barcode_enable_asn", Boolean),
    ("barcode_asn_prefix", Words { longest: 32 }),
    ("barcode_upscale", Decimal { from: 1 }),
    ("barcode_dpi", COUNT),
    ("barcode_max_pages", COUNT),
    ("barcode_enable_tag", Boolean),
    ("barcode_tag_split", Boolean),
    ("barcode_store_values", Boolean),
    ("remote_ocr_engine", Choice(&["azureai"])),
    ("remote_ocr_endpoint", Address),
    ("remote_ocr_mode", Choice(&["always", "workflow_only"])),
    ("ai_enabled", Boolean),
    (
        "llm_embedding_backend",
        Choice(&["openai-like", "huggingface", "ollama"]),
    ),
    ("llm_embedding_model", Words { longest: 128 }),
    ("llm_embedding_endpoint", Address),
    ("llm_embedding_chunk_size", COUNT),
    ("llm_context_size", COUNT),
    ("llm_backend", Choice(&["openai-like", "ollama"])),
    ("llm_model", Words { longest: 128 }),
    ("llm_endpoint", Address),
    ("llm_output_language", Words { longest: 32 }),
    ("llm_request_timeout", COUNT),
];

/// The environment variable that counts if nothing is saved.
pub fn variable(name: &str) -> String {
    let (prefix, name) = match name {
        "archive_file_generation" | "app_title" | "app_logo" | "ai_enabled" => ("", name),
        "unpaper_clean" => ("OCR_", "clean"),
        "barcodes_enabled" => ("CONSUMER_", "enable_barcodes"),
        "barcode_enable_tiff_support" => ("CONSUMER_", "barcode_tiff_support"),
        "barcode_enable_asn" => ("CONSUMER_", "enable_asn_barcode"),
        "barcode_asn_prefix" => ("CONSUMER_", "asn_barcode_prefix"),
        "barcode_enable_tag" => ("CONSUMER_", "enable_tag_barcode"),
        "barcode_tag_mapping" => ("CONSUMER_", "tag_barcode_mapping"),
        "barcode_tag_split" => ("CONSUMER_", "tag_barcode_split"),
        "barcode_store_values" => ("CONSUMER_", "store_barcode_values"),
        _ if name.starts_with("barcode_") => ("CONSUMER_", name),
        _ if name.starts_with("remote_ocr_") => ("", name),
        _ if name.starts_with("llm_") => ("AI_", name),
        _ => ("OCR_", name),
    };
    format!("PAPERLESS_{prefix}{}", name.to_ascii_uppercase())
}

/// Whether Depaper uses the setting. It stores the others for a function that comes later,
/// so that a takeover loses nothing.
pub fn has_effect(name: &str) -> bool {
    if matches!(
        name,
        "barcode_store_values"
            | "barcode_enable_tiff_support"
            | "barcode_dpi"
            | "barcode_max_pages"
            | "barcode_upscale"
    ) {
        return true;
    }
    let later = ["barcode", "remote_ocr_", "ai_", "llm_"];
    !later.iter().any(|beginning| name.starts_with(beginning))
}

/// What the API shows in place of a secret.
const MASK: &str = "**********";

const COUNT: Form = Count {
    last: i32::MAX as i64,
};
const LONGEST_ADDRESS: usize = 256;
const LONGEST_SECRET: usize = 1024;

/// MariaDB has place for 65,535 bytes, and a character has up to four.
const LONGEST_JSON: usize = 16_000;

/// What a valid value does.
#[derive(Clone, Debug, PartialEq)]
pub enum New {
    /// The text for the database.
    Value(String),
    /// Nothing is saved, so the environment counts again.
    Nothing,
    /// A client has sent the mask of a secret back.
    Unchanged,
}

impl Form {
    /// Checks a value of a client. It can come from JSON or from a form, where
    /// everything is a text.
    pub fn read(self, name: &str, value: &Value) -> Result<New, Text> {
        // An object would lose the order of its keys only here, so a text is
        // the better way.
        if let (Arguments | Mapping, Value::Object(object)) = (self, value) {
            return self.read_json(&Value::Object(object.clone()).to_string());
        }
        let text = match value {
            Value::Null => return Ok(New::Nothing),
            Value::String(text) => text.trim().to_owned(),
            Value::Bool(value) if self == Boolean => value.to_string(),
            Value::Number(number) => number.to_string(),
            _ => return Err(self.expected()),
        };
        if text.contains('\0') {
            return Err(Text::CharacterZero);
        }
        // An empty text must not remove a file.
        if text.is_empty() && self != Logo {
            return Ok(New::Nothing);
        }
        let new = match self {
            Choice(choices) if choices.contains(&text.as_str()) => json!(text),
            Choice(_) | Logo => return Err(self.expected()),
            Count { last } => {
                // 1.0 is a whole number too.
                let number = text.strip_suffix(".0").unwrap_or(&text).parse::<i64>();
                match number {
                    Ok(number) if (1..=last).contains(&number) => json!(number),
                    _ => return Err(self.expected()),
                }
            }
            Decimal { from } => match text.parse::<f64>() {
                Ok(number) if number.is_finite() && number >= from as f64 => json!(number),
                _ => return Err(self.expected()),
            },
            Boolean => match text.to_lowercase().as_str() {
                "true" | "t" | "yes" | "y" | "on" | "1" => json!(true),
                "false" | "f" | "no" | "n" | "off" | "0" => json!(false),
                "null" => return Ok(New::Nothing),
                _ => return Err(self.expected()),
            },
            Words { longest } => {
                check_length(&text, longest)?;
                if name == LANGUAGE && Languages::parse(&text).is_err() {
                    return Err(Text::WrongRecognitionLanguage { language: text });
                }
                json!(text)
            }
            Address => {
                check_length(&text, LONGEST_ADDRESS)?;
                let address = Url::parse(&text).ok();
                let is_right = address.is_some_and(|address| {
                    matches!(address.scheme(), "http" | "https") && address.has_host()
                });
                // The parser removes such characters without a word.
                if !is_right || text.contains(|c: char| c.is_whitespace() || c.is_control()) {
                    return Err(self.expected());
                }
                json!(text)
            }
            Secret if text.bytes().all(|byte| byte == b'*') => return Ok(New::Unchanged),
            Secret => {
                check_length(&text, LONGEST_SECRET)?;
                json!(text)
            }
            Arguments | Mapping => return self.read_json(&text),
        };
        Ok(New::Value(new.to_string()))
    }

    fn read_json(self, text: &str) -> Result<New, Text> {
        check_length(text, LONGEST_JSON)?;
        let object = match serde_json::from_str(text) {
            Ok(Value::Null) => return Ok(New::Nothing),
            Ok(Value::Object(object)) => object,
            Ok(_) => return Err(self.expected()),
            Err(_) => return Err(Text::NoJson),
        };
        if self == Mapping {
            if !object.values().all(Value::is_string) {
                return Err(self.expected());
            }
        } else if let (_, refusals) = UserArguments::read(text)
            && let Some(refusal) = refusals.first()
        {
            return Err(Text::WrongOption {
                option: refusal.option.clone().unwrap_or_default(),
                reason: refusal.reason.clone(),
            });
        }
        // The spelling stays, and with it the order of a mapping.
        Ok(New::Value(text.into()))
    }

    fn expected(self) -> Text {
        match self {
            Choice(_) => Text::NoChoice,
            Count { last } => Text::NumberOutOfRange { first: 1, last },
            Decimal { from } => Text::NumberTooSmall { first: from },
            Boolean => Text::NoBoolean,
            Words { .. } | Secret => Text::NoText,
            Address => Text::NoWebAddress,
            Arguments => Text::NoObject,
            Mapping => Text::NoObjectWithTexts,
            Logo => Text::LogoIsNoFile,
        }
    }

    /// The value for the API, from the text in the database. An old
    /// installation can have a value that has no meaning.
    pub fn shown(self, stored: &str) -> Value {
        if self == Secret && crate::secret::is_sealed(stored) {
            return MASK.into();
        }
        let value = serde_json::from_str(stored).unwrap_or(Value::Null);
        match (self, value) {
            (_, Value::Null) => Value::Null,
            (Arguments | Mapping, _) => stored.into(),
            (Secret | Logo, Value::String(text)) if text.is_empty() => Value::Null,
            (Secret, _) => MASK.into(),
            (Decimal { .. }, value) => value.as_f64().into(),
            (_, value) => value,
        }
    }
}

fn check_length(text: &str, longest: usize) -> Result<(), Text> {
    match text.chars().count() > longest {
        true => Err(Text::TextTooLong {
            characters: longest,
        }),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str) -> Form {
        CONFIGURATION
            .into_iter()
            .find(|(other, _)| *other == name)
            .unwrap()
            .1
    }

    fn read(name: &str, value: Value) -> Result<New, Text> {
        form(name).read(name, &value)
    }

    /// The texts for the database of values that are right.
    fn is_saved(name: &str, values: &[(Value, &str)]) {
        for (value, stored) in values {
            let expected = Ok(New::Value((*stored).into()));
            assert_eq!(read(name, value.clone()), expected, "{name}: {value}");
        }
    }

    fn is_refused(name: &str, values: &[Value]) {
        for value in values {
            assert!(read(name, value.clone()).is_err(), "{name}: {value}");
        }
    }

    #[test]
    fn nothing_is_a_value_of_each_setting() {
        for (name, _) in CONFIGURATION {
            assert_eq!(read(name, json!(null)), Ok(New::Nothing), "{name}");
            for empty in [json!(""), json!("  ")] {
                let expected = match name {
                    LOGO => Err(Text::LogoIsNoFile),
                    _ => Ok(New::Nothing),
                };
                assert_eq!(read(name, empty), expected, "{name}");
            }
            is_refused(name, &[json!([]), json!([1]), json!("a\0b")]);
        }
    }

    #[test]
    fn numbers_and_booleans_can_be_texts() {
        is_saved(
            "pages",
            &[(json!(1), "1"), (json!("3"), "3"), (json!(2.0), "2")],
        );
        let much = i64::from(i32::MAX) + 1;
        is_refused(
            "pages",
            &[json!(0), json!(-1), json!(1.5), json!("a"), json!(much)],
        );
        is_refused("pages", &[json!(true), json!({})]);
        is_saved("image_dpi", &[(json!(9600), "9600")]);
        is_refused("image_dpi", &[json!(0), json!(9601)]);
        is_saved(
            "max_image_pixels",
            &[
                (json!(0), "0.0"),
                (json!("2e6"), "2000000.0"),
                (json!(1.5), "1.5"),
            ],
        );
        is_refused(
            "max_image_pixels",
            &[json!(-0.1), json!("NaN"), json!("inf")],
        );
        is_saved("barcode_upscale", &[(json!(1), "1.0")]);
        is_refused("barcode_upscale", &[json!(0.9)]);
        is_saved(
            "deskew",
            &[
                (json!(false), "false"),
                (json!("false"), "false"),
                (json!(0), "false"),
                (json!("True"), "true"),
            ],
        );
        assert_eq!(read("deskew", json!("null")), Ok(New::Nothing));
        is_refused("deskew", &[json!("maybe"), json!(2), json!({})]);
    }

    #[test]
    fn texts_have_limits() {
        is_saved("mode", &[(json!("off"), r#""off""#)]);
        is_refused("mode", &[json!("Off"), json!("skip"), json!(false)]);
        is_saved(
            "app_title",
            &[(json!(" ä\"b "), r#""ä\"b""#), (json!(5), r#""5""#)],
        );
        for (name, longest) in [
            ("app_title", 48),
            ("barcode_string", 32),
            ("llm_model", 128),
        ] {
            assert!(read(name, json!("ä".repeat(longest))).is_ok());
            is_refused(name, &[json!("ä".repeat(longest + 1)), json!(true)]);
        }
        is_saved("language", &[(json!("deu+chi_sim"), r#""deu+chi_sim""#)]);
        is_refused("language", &[json!("../eng"), json!("deu eng")]);
    }

    #[test]
    fn an_address_needs_a_host() {
        for right in ["http://10.0.0.1:11434", "https://ai.example.test/v1?a=b"] {
            is_saved("llm_endpoint", &[(json!(right), &json!(right).to_string())]);
        }
        let long = format!("https://example.test/{}", "a".repeat(LONGEST_ADDRESS));
        for wrong in [
            "example.test",
            "ftp://example.test/",
            "file:///etc/passwd",
            "http://",
            "https://exam\nple.test/",
            "javascript:alert(1)",
            &long,
        ] {
            is_refused("llm_endpoint", &[json!(wrong)]);
        }
    }

    #[test]
    fn a_secret_is_only_shown_as_a_mask() {
        is_saved("llm_api_key", &[(json!(" a*b "), r#""a*b""#)]);
        for mask in ["*", MASK] {
            assert_eq!(read("llm_api_key", json!(mask)), Ok(New::Unchanged));
        }
        is_refused("llm_api_key", &[json!("a".repeat(LONGEST_SECRET + 1))]);
        assert_eq!(Secret.shown(r#""a*b""#), json!(MASK));
        assert_eq!(Secret.shown(r#""""#), Value::Null);
        // v3.6.3 leaves an empty text when somebody removes the logo.
        assert_eq!(Logo.shown(r#""""#), Value::Null);
    }

    #[test]
    fn a_json_text_stays_as_it_is() {
        let spelling = r#"{"optimize":1,  "deskew": true}"#;
        is_saved(
            "user_args",
            &[(json!(spelling), spelling), (json!("{}"), "{}")],
        );
        is_saved(
            "user_args",
            &[(json!({ "optimize": 1 }), r#"{"optimize":1}"#)],
        );
        is_refused(
            "user_args",
            &[
                json!("[1]"),
                json!("{"),
                json!(r#"{"output_file": "/tmp/a"}"#),
                json!(r#"{"input_file_or_options": "/tmp/a"}"#),
                json!(r#"{"sidecar": "/tmp/a"}"#),
                json!({ "sidecar": "/tmp/a" }),
                json!(r#"{"no_such_option": 1}"#),
                json!(r#"{"deskew": "maybe"}"#),
            ],
        );
        let mapping = r#"{"b": "1", "a": "\\g<1>"}"#;
        is_saved("barcode_tag_mapping", &[(json!(mapping), mapping)]);
        is_refused(
            "barcode_tag_mapping",
            &[json!(r#"{"a": 1}"#), json!({ "a": null }), json!("a")],
        );
        let long = json!({ "a": "b".repeat(LONGEST_JSON) });
        is_refused(
            "barcode_tag_mapping",
            &[long.clone(), json!(long.to_string())],
        );
        assert_eq!(read("user_args", json!("null")), Ok(New::Nothing));
        assert_eq!(Mapping.shown(mapping), json!(mapping));
    }

    #[test]
    fn a_stored_value_without_a_meaning_is_not_shown() {
        for (_, form) in CONFIGURATION {
            assert_eq!(form.shown("{"), Value::Null);
            assert_eq!(form.shown("null"), Value::Null);
        }
        assert_eq!(Decimal { from: 0 }.shown("3"), json!(3.0));
    }
}
