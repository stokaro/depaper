//! `PAPERLESS_OCR_USER_ARGS`: options with the names of OCRmyPDF.
//!
//! Depaper does not pass them to a program. It knows a list of options and
//! does the same thing itself. Every other option is refused by name, so that
//! nobody has to guess whether an option works.

use serde_json::{Map, Value};

use crate::error::SettingsError;
use crate::settings::{Clean, Colors, Languages, Mode, Output, Pages, Settings};

/// The options on the list, in the order in which they take effect.
const OPTIONS: &[&str] = &[
    "output_type",
    "language",
    "pages",
    "image_dpi",
    "max_image_mpixels",
    "color_conversion_strategy",
    "deskew",
    "clean",
    "clean_final",
    "rotate_pages",
    "rotate_pages_threshold",
    "skip_text",
    "redo_ocr",
    "force_ocr",
    "jobs",
    "title",
    "author",
    "invalidate_digital_signatures",
    "continue_on_soft_render_error",
    "optimize",
    "unpaper_args",
];

/// The entrance also cuts the number to what the server allows.
const MOST_JOBS: u32 = 256;

/// The server chooses the files.
const RESERVED: &[&str] = &["input_file_or_options", "output_file", "sidecar"];

/// Arguments of unpaper that switch off a step. Depaper has only the first of
/// these steps, so the others are true without an effect.
const UNPAPER_STEPS: &[&str] = &[
    "--no-noisefilter",
    "--no-blackfilter",
    "--no-blurfilter",
    "--no-border",
    "--no-border-align",
    "--no-border-scan",
    "--no-deskew",
    "--no-grayfilter",
    "--no-mask-center",
    "--no-mask-scan",
    "--no-wipe",
];

/// Options on the list. Their values are checked when they are used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserArguments(Map<String, Value>);

/// Something in the text that has no effect, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Nothing if the whole text is refused.
    pub option: Option<String>,
    pub reason: String,
}

impl UserArguments {
    /// Reads a JSON object. The result has the options that work, and the
    /// refusals name everything else. The API takes a text only without
    /// refusals. For the environment, a refusal is a warning.
    pub fn read(text: &str) -> (Self, Vec<Refusal>) {
        let whole = |reason: &str| {
            let refusal = Refusal {
                option: None,
                reason: reason.into(),
            };
            (Self::default(), vec![refusal])
        };
        if text.trim().is_empty() {
            return Default::default();
        }
        let options = match serde_json::from_str(text) {
            Ok(Value::Object(options)) => options,
            Ok(Value::Null) => return Default::default(),
            Ok(_) => return whole("it must be a JSON object"),
            Err(_) => return whole("it is not valid JSON"),
        };
        let mut result = Self::default();
        let mut refusals = Vec::new();
        for (option, value) in options {
            let reason = if RESERVED.contains(&option.as_str()) {
                Some("the server chooses the files".to_owned())
            } else if !OPTIONS.contains(&option.as_str()) {
                Some("Depaper does not support this option".to_owned())
            } else if option == "unpaper_args" {
                unpaper_refusal(&value)
            } else {
                None
            };
            match reason {
                None => _ = result.0.insert(option, value),
                Some(reason) => refusals.push(Refusal {
                    option: Some(crate::child::plain(&option)),
                    reason,
                }),
            }
        }
        (result, refusals)
    }

    /// The settings with these options. An option wins over the setting with
    /// the same meaning, except for the largest number of pixels.
    pub fn apply(&self, settings: &Settings) -> Result<Settings, SettingsError> {
        let mut result = settings.clone();
        for option in OPTIONS {
            if let Some(value) = self.0.get(*option) {
                set(&mut result, option, value).ok_or_else(|| SettingsError::Value {
                    name: format!("the option {option} in PAPERLESS_OCR_USER_ARGS"),
                    reason: "its value has the wrong type or is not allowed".into(),
                })?;
            }
        }
        if settings.max_image_pixels.is_some() {
            result.max_image_pixels = settings.max_image_pixels;
        }
        Ok(result)
    }
}

/// Returns nothing if the value cannot be used.
fn set(settings: &mut Settings, option: &str, value: &Value) -> Option<()> {
    let positive = || {
        value
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .filter(|number| *number > 0)
    };
    let text = || value.as_str().map(str::to_owned);
    match option {
        "output_type" => {
            settings.output = match value.as_str()? {
                "pdf" => Output::Pdf,
                "pdfa" | "pdfa-2" => Output::PdfA2,
                "pdfa-1" => Output::PdfA1,
                "pdfa-3" => Output::PdfA3,
                _ => return None,
            }
        }
        "language" => {
            let codes = match value {
                Value::Array(codes) => {
                    let codes = codes.iter().map(Value::as_str);
                    codes.collect::<Option<Vec<_>>>()?.join("+")
                }
                _ => text()?,
            };
            settings.languages = Languages::parse(&codes).ok()?;
        }
        "pages" => {
            settings.pages = match value {
                Value::Number(count) => Pages::first(count.as_i64()?),
                _ => Pages::parse(value.as_str()?)?,
            }
        }
        "image_dpi" => settings.image_dpi = Some(positive()?),
        "max_image_mpixels" => {
            let millions = value.as_f64().filter(|millions| *millions >= 0.0)?;
            settings.max_image_pixels = Some(millions * 1e6);
        }
        "color_conversion_strategy" => {
            settings.colors = match value.as_str()? {
                "Gray" => Colors::Gray,
                "RGB" | "LeaveColorUnchanged" | "UseDeviceIndependentColor" | "CMYK" => {
                    Colors::Unchanged
                }
                _ => return None,
            }
        }
        "deskew" => settings.deskew = value.as_bool()?,
        "clean" => {
            settings.clean = match (value.as_bool()?, settings.clean) {
                (false, _) => Clean::None,
                (true, Clean::None) => Clean::Input,
                (true, clean) => clean,
            }
        }
        "clean_final" => {
            settings.clean = match (value.as_bool()?, settings.clean) {
                (true, _) => Clean::Final,
                (false, Clean::Final) => Clean::Input,
                (false, clean) => clean,
            }
        }
        "rotate_pages" => settings.rotate = value.as_bool()?,
        "rotate_pages_threshold" => {
            settings.rotate_threshold = value.as_f64().filter(|threshold| *threshold >= 0.0)?;
        }
        "skip_text" | "redo_ocr" | "force_ocr" => {
            if value.as_bool()? {
                settings.mode = match option {
                    "skip_text" => Mode::Auto,
                    "redo_ocr" => Mode::Redo,
                    _ => Mode::Force,
                };
            }
        }
        "jobs" => {
            let jobs = positive().filter(|jobs| *jobs <= MOST_JOBS)?;
            settings.pages_at_once = jobs as usize;
        }
        "title" => settings.title = Some(text()?),
        "author" => settings.author = Some(text()?),
        "invalidate_digital_signatures" => settings.ignore_signatures = value.as_bool()?,
        // A page that cannot be kept becomes a picture, so there are no such
        // errors.
        "continue_on_soft_render_error" => _ = value.as_bool()?,
        "optimize" => {
            settings.optimize = value.as_u64().filter(|level| *level <= 3)? as u8;
        }
        "unpaper_args" => {
            let mut steps = value.as_str()?.split_whitespace();
            if steps.any(|step| step == UNPAPER_STEPS[0]) {
                settings.remove_dots = false;
            }
        }
        _ => return None,
    }
    Some(())
}

fn unpaper_refusal(value: &Value) -> Option<String> {
    let Some(arguments) = value.as_str() else {
        return Some("it must be a text".into());
    };
    let unknown = arguments
        .split_whitespace()
        .find(|argument| !UNPAPER_STEPS.contains(argument))?;
    let unknown = crate::child::plain(unknown);
    Some(format!(
        "Depaper cleans pages itself and does not know the argument {unknown}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(text: &str) -> Result<Settings, SettingsError> {
        let (arguments, refusals) = UserArguments::read(text);
        assert_eq!(refusals, []);
        arguments.apply(&Settings::default())
    }

    #[test]
    fn an_option_wins_over_the_setting_with_the_same_meaning() {
        let settings = applied(
            r#"{"output_type": "pdfa-3", "language": ["deu", "eng"], "deskew": false,
                "clean_final": true, "redo_ocr": true, "pages": "2-3", "title": "A",
                "unpaper_args": "--no-noisefilter --no-wipe", "optimize": 3}"#,
        );
        let expected = Settings {
            output: Output::PdfA3,
            languages: Languages::parse("deu+eng").unwrap(),
            deskew: false,
            clean: Clean::Final,
            mode: Mode::Redo,
            pages: Pages::parse("2-3").unwrap(),
            title: Some("A".into()),
            remove_dots: false,
            optimize: 3,
            ..Settings::default()
        };
        assert_eq!(settings.unwrap(), expected);
    }

    #[test]
    fn the_setting_for_the_pixels_wins_over_the_option() {
        let (arguments, _) = UserArguments::read(r#"{"max_image_mpixels": 0.01}"#);
        let mut settings = Settings::default();
        let limit = |settings: &Settings| arguments.apply(settings).unwrap().max_image_pixels;
        assert_eq!(limit(&settings), Some(10_000.0));
        settings.max_image_pixels = Some(1e8);
        assert_eq!(limit(&settings), Some(1e8));
    }

    #[test]
    fn a_wrong_value_is_named() {
        for (text, name) in [
            (r#"{"deskew": "maybe"}"#, "deskew"),
            (r#"{"optimize": 4}"#, "optimize"),
            (r#"{"image_dpi": 0}"#, "image_dpi"),
            (r#"{"jobs": 500}"#, "jobs"),
            (r#"{"language": "../x"}"#, "language"),
            (r#"{"output_type": "none"}"#, "output_type"),
        ] {
            let error = applied(text).unwrap_err().to_string();
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn what_is_not_on_the_list_is_refused_and_the_rest_works() {
        let (arguments, refusals) = UserArguments::read(
            r#"{"output_file": "/tmp/x", "plugins": ["a.py"], "ghostscript_x": 1,
                "unpaper_args": "--black-threshold 0.3", "deskew": false}"#,
        );
        let mut names: Vec<_> = refusals
            .iter()
            .filter_map(|r| r.option.as_deref())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            ["ghostscript_x", "output_file", "plugins", "unpaper_args"]
        );
        let unpaper = refusals
            .iter()
            .find(|r| r.option.as_deref() == Some("unpaper_args"));
        assert!(unpaper.unwrap().reason.contains("--black-threshold"));
        assert!(!arguments.apply(&Settings::default()).unwrap().deskew);
        for text in ["[1]", "5", "abc"] {
            let (arguments, refusals) = UserArguments::read(text);
            assert_eq!(
                (arguments, refusals.len()),
                (UserArguments::default(), 1),
                "{text}"
            );
        }
        for text in ["", "null", "{}"] {
            assert_eq!(UserArguments::read(text), Default::default(), "{text}");
        }
    }
}
