//! `PAPERLESS_OCR_USER_ARGS`: options with the names of OCRmyPDF.
//!
//! Depaper does not pass them to a program. It knows a list of options and
//! does the same thing itself. Every other option is refused by name, so that
//! nobody has to guess whether an option works.

use serde_json::{Map, Value};

use crate::settings::{Clean, Colors, Languages, MOST_DPI, Mode, Output, Pages, Settings};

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

/// Arguments of unpaper that switch off a step. Depaper has only the first two
/// of these steps, so the others are true without an effect.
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

/// Options on the list with values that have a meaning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserArguments(Map<String, Value>);

/// Something in the text that has no effect, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Nothing if the whole text is refused.
    pub option: Option<String>,
    pub reason: String,
    /// An option we recognize can be saved even if the value has no effect.
    pub prevents_save: bool,
}

impl UserArguments {
    /// Reads a JSON object. The result has the options that work, and the
    /// refusals name everything else. The API refuses unknown options and
    /// switches. In the environment every refusal is a warning.
    pub fn read(text: &str) -> (Self, Vec<Refusal>) {
        let whole = |reason: &str| {
            let refusal = Refusal {
                option: None,
                reason: reason.into(),
                prevents_save: true,
            };
            (Self::default(), vec![refusal])
        };
        if text.trim().is_empty() {
            return Default::default();
        }
        let options = match serde_json::from_str(text) {
            Ok(Value::Object(options)) => options,
            Ok(_) => return whole("it must be a JSON object"),
            Err(_) => return whole("it is not valid JSON"),
        };
        let mut result = Self::default();
        let mut refusals = Vec::new();
        for (option, value) in options {
            let unsupported = if RESERVED.contains(&option.as_str()) {
                Some("the server chooses the files".to_owned())
            } else if !OPTIONS.contains(&option.as_str()) {
                Some("Depaper does not support this option".to_owned())
            } else if option == "unpaper_args" {
                unpaper_refusal(&value)
            } else {
                None
            };
            if unsupported.is_none() && set(&mut Settings::default(), &option, &value).is_some() {
                result.0.insert(option, value);
            } else {
                refusals.push(Refusal {
                    option: Some(crate::child::plain(&option)),
                    prevents_save: unsupported.is_some(),
                    reason: unsupported.unwrap_or_else(|| {
                        "its value has the wrong type or is not allowed".to_owned()
                    }),
                });
            }
        }
        (result, refusals)
    }

    /// Whether this option selects a value. A false mode switch leaves the current mode alone.
    pub fn sets(&self, option: &str) -> bool {
        match self.0.get(option) {
            None => false,
            Some(value) if matches!(option, "skip_text" | "redo_ocr" | "force_ocr") => {
                truth(value) == Some(true)
            }
            Some(_) => true,
        }
    }

    /// The settings with these options. An option wins over the setting with
    /// the same meaning, except for the largest number of pixels.
    #[must_use]
    pub fn apply(&self, settings: &Settings) -> Settings {
        let mut result = settings.clone();
        if settings.mode == Mode::Off {
            return result;
        }
        for option in OPTIONS {
            if let Some(value) = self.0.get(*option) {
                let has_meaning = set(&mut result, option, value).is_some();
                debug_assert!(has_meaning, "{option} was checked before");
            }
        }
        if settings.mode == Mode::Auto && result.mode != Mode::Auto {
            result.skip_usable_pdfs = true;
        }
        if settings.max_image_pixels.is_some() {
            result.max_image_pixels = settings.max_image_pixels;
        }
        result
    }
}

/// Returns nothing if the value has no meaning.
///
/// The reference takes a number or a truth value also as a text, and a truth
/// value as a number. With `null` it does not go back to the setting of the
/// server, but to the default of OCRmyPDF.
fn set(settings: &mut Settings, option: &str, value: &Value) -> Option<()> {
    let defaults = Settings::default();
    let is_null = value.is_null();
    let truth = || {
        if is_null {
            return Some(false);
        }
        truth(value)
    };
    let text = || value.as_str().map(str::to_owned);
    match option {
        "output_type" if is_null => settings.output = defaults.output,
        "output_type" => {
            settings.output = match value.as_str()? {
                "pdf" => Output::Pdf,
                "auto" | "pdfa" | "pdfa-2" => Output::PdfA2,
                "pdfa-1" => Output::PdfA1,
                "pdfa-3" => Output::PdfA3,
                _ => return None,
            }
        }
        "language" if is_null => settings.languages = defaults.languages,
        "language" => {
            let codes = match value {
                Value::Array(codes) => {
                    let codes = codes.iter().map(Value::as_str);
                    codes.collect::<Option<Vec<_>>>()?.join("+")
                }
                _ => text().filter(|codes| !codes.trim().is_empty())?,
            };
            settings.languages = Languages::parse(&codes).ok()?;
        }
        "pages" if is_null => settings.pages = defaults.pages,
        "pages" => {
            settings.pages = match value {
                Value::Number(_) => Pages::first(whole(value)?),
                // Here the first page has the number 0.
                Value::Array(pages) => {
                    let page = |page| whole(page).and_then(|page| u32::try_from(page).ok());
                    Pages::with_indexes(pages.iter().map(page).collect::<Option<Vec<_>>>()?)?
                }
                _ => Pages::parse(value.as_str()?)?,
            }
        }
        "image_dpi" if is_null => settings.image_dpi = None,
        "image_dpi" if value.is_boolean() => return None,
        "image_dpi" => {
            settings.image_dpi = Some(positive(value).filter(|dpi| *dpi <= MOST_DPI)?);
        }
        "max_image_mpixels" if is_null => settings.max_image_pixels = None,
        "max_image_mpixels" => settings.max_image_pixels = Some(from_zero(value)? * 1e6),
        "color_conversion_strategy" if is_null => settings.colors = defaults.colors,
        "color_conversion_strategy" => {
            settings.colors = match value.as_str()? {
                "Gray" => Colors::Gray,
                "RGB" | "LeaveColorUnchanged" | "UseDeviceIndependentColor" | "CMYK" => {
                    Colors::Unchanged
                }
                _ => return None,
            }
        }
        "deskew" => settings.deskew = truth()?,
        "clean" => {
            settings.clean = match (truth()?, settings.clean) {
                (false, _) => Clean::None,
                (true, Clean::None) => Clean::Input,
                (true, clean) => clean,
            }
        }
        "clean_final" => {
            settings.clean = match (truth()?, settings.clean) {
                (true, _) => Clean::Final,
                (false, Clean::Final) => Clean::Input,
                (false, clean) => clean,
            }
        }
        "rotate_pages" => settings.rotate = truth()?,
        "rotate_pages_threshold" if is_null => {
            settings.rotate_threshold = defaults.rotate_threshold;
        }
        "rotate_pages_threshold" => settings.rotate_threshold = from_zero(value)?,
        "skip_text" | "redo_ocr" | "force_ocr" => {
            if truth()? {
                settings.mode = match option {
                    "skip_text" => Mode::Auto,
                    "redo_ocr" => Mode::Redo,
                    _ => Mode::Force,
                };
            }
        }
        "jobs" if is_null => {}
        "jobs" => {
            let jobs = positive(value).filter(|jobs| *jobs <= MOST_JOBS)?;
            settings.pages_at_once = jobs as usize;
        }
        "title" if is_null => settings.title = None,
        "title" => settings.title = Some(text()?),
        "author" if is_null => settings.author = None,
        "author" => settings.author = Some(text()?),
        "invalidate_digital_signatures" => settings.ignore_signatures = truth()?,
        // A page that cannot be kept becomes a picture, so there are no such
        // errors.
        "continue_on_soft_render_error" => _ = truth()?,
        "optimize" if is_null => settings.optimize = defaults.optimize,
        // There is nothing above 3, and the reference takes such a number too.
        "optimize" => settings.optimize = u8::try_from(whole(value)?.min(3)).ok()?,
        "unpaper_args" => {
            let arguments = unpaper_arguments(value)?;
            settings.remove_dots &= !arguments.contains(&UNPAPER_STEPS[0]);
            settings.remove_borders &= !arguments.contains(&UNPAPER_STEPS[1]);
        }
        _ => return None,
    }
    Some(())
}

fn truth(value: &Value) -> Option<bool> {
    let is_one = |number: f64| match number {
        0.0 => Some(false),
        1.0 => Some(true),
        _ => None,
    };
    match value {
        Value::Bool(value) => Some(*value),
        Value::Number(number) => is_one(number.as_f64()?),
        Value::String(text) => match text.to_lowercase().as_str() {
            "true" | "t" | "yes" | "y" | "on" | "1" => Some(true),
            "false" | "f" | "no" | "n" | "off" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Bool(value) => f64::from(u8::from(*value)),
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => text.trim().parse().ok()?,
        _ => return None,
    };
    number.is_finite().then_some(number)
}

fn from_zero(value: &Value) -> Option<f64> {
    number(value).filter(|number| *number >= 0.0)
}

/// A number such as 4.0 is a whole one too.
fn whole(value: &Value) -> Option<i64> {
    const EXACT: f64 = (1_i64 << 53) as f64;
    let number = number(value)?;
    (number.fract() == 0.0 && number.abs() <= EXACT).then_some(number as i64)
}

fn positive(value: &Value) -> Option<u32> {
    let number = whole(value).and_then(|number| u32::try_from(number).ok());
    number.filter(|number| *number > 0)
}

/// The arguments as one text or as a list.
fn unpaper_arguments(value: &Value) -> Option<Vec<&str>> {
    match value {
        Value::Null => Some(Vec::new()),
        Value::String(text) => Some(text.split_whitespace().collect()),
        Value::Array(arguments) => arguments.iter().map(Value::as_str).collect(),
        _ => None,
    }
}

fn unpaper_refusal(value: &Value) -> Option<String> {
    let is_unknown = |argument: &&str| !UNPAPER_STEPS.contains(argument);
    // A bad value elsewhere in a list must not hide an unsupported switch.
    let unknown = match value {
        Value::Array(values) => values.iter().filter_map(Value::as_str).find(is_unknown),
        Value::String(text) => text.split_whitespace().find(is_unknown),
        _ => None,
    }?;
    let unknown = crate::child::plain(unknown);
    Some(format!(
        "Depaper cleans pages itself and does not know the argument {unknown}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(text: &str) -> Settings {
        applied_to(&Settings::default(), text)
    }

    fn applied_to(settings: &Settings, text: &str) -> Settings {
        let (arguments, refusals) = UserArguments::read(text);
        assert_eq!(refusals, [], "{text}");
        arguments.apply(settings)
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
            skip_usable_pdfs: true,
            pages: Pages::parse("2-3").unwrap(),
            title: Some("A".into()),
            remove_dots: false,
            optimize: 3,
            ..Settings::default()
        };
        assert_eq!(settings, expected);
    }

    #[test]
    fn the_setting_for_the_pixels_wins_over_the_option() {
        let (arguments, _) = UserArguments::read(r#"{"max_image_mpixels": 0.01}"#);
        let mut settings = Settings::default();
        let limit = |settings: &Settings| arguments.apply(settings).max_image_pixels;
        assert_eq!(limit(&settings), Some(10_000.0));
        settings.max_image_pixels = Some(1e8);
        assert_eq!(limit(&settings), Some(1e8));
    }

    /// The reference imports a scan with each of these texts.
    #[test]
    fn numbers_and_truth_values_can_be_texts() {
        type Change = fn(&mut Settings);
        let cases: [(&str, Change); 28] = [
            (r#"{"jobs": "4"}"#, |s| s.pages_at_once = 4),
            (r#"{"jobs": 4.0}"#, |s| s.pages_at_once = 4),
            (r#"{"jobs": "4.0"}"#, |s| s.pages_at_once = 4),
            (r#"{"jobs": true}"#, |s| s.pages_at_once = 1),
            (r#"{"optimize": "3"}"#, |s| s.optimize = 3),
            (r#"{"optimize": 4}"#, |s| s.optimize = 3),
            (r#"{"optimize": 2.0}"#, |s| s.optimize = 2),
            (r#"{"deskew": "off"}"#, |s| s.deskew = false),
            (r#"{"deskew": "False"}"#, |s| s.deskew = false),
            (r#"{"deskew": 0}"#, |s| s.deskew = false),
            (r#"{"deskew": 1}"#, |_| {}),
            (r#"{"deskew": "TRUE"}"#, |_| {}),
            (r#"{"image_dpi": "300"}"#, |s| s.image_dpi = Some(300)),
            (r#"{"image_dpi": 300.0}"#, |s| s.image_dpi = Some(300)),
            (r#"{"output_type": "auto"}"#, |_| {}),
            (r#"{"max_image_mpixels": "1e2"}"#, |s| {
                s.max_image_pixels = Some(1e8)
            }),
            (r#"{"max_image_mpixels": 0}"#, |s| {
                s.max_image_pixels = Some(0.0)
            }),
            (r#"{"rotate_pages_threshold": "5"}"#, |s| {
                s.rotate_threshold = 5.0
            }),
            (r#"{"invalidate_digital_signatures": "true"}"#, |s| {
                s.ignore_signatures = true
            }),
            (r#"{"force_ocr": "true"}"#, |s| {
                s.mode = Mode::Force;
                s.skip_usable_pdfs = true;
            }),
            (r#"{"skip_text": null, "force_ocr": 1}"#, |s| {
                s.mode = Mode::Force;
                s.skip_usable_pdfs = true;
            }),
            (r#"{"clean": "false"}"#, |s| s.clean = Clean::None),
            (r#"{"clean_final": "true"}"#, |s| s.clean = Clean::Final),
            (r#"{"unpaper_args": ["--no-noisefilter"]}"#, |s| {
                s.remove_dots = false
            }),
            (r#"{"unpaper_args": "--no-blackfilter --no-wipe"}"#, |s| {
                s.remove_borders = false
            }),
            (r#"{"continue_on_soft_render_error": "true"}"#, |_| {}),
            (r#"{"language": ["deu+eng"]}"#, |s| {
                s.languages = Languages::parse("deu+eng").unwrap();
            }),
            // In a list, the first page has the number 0.
            (r#"{"pages": [1, 2]}"#, |s| {
                s.pages = Pages::parse("2,3").unwrap()
            }),
        ];
        for (text, change) in cases {
            let mut expected = Settings::default();
            change(&mut expected);
            assert_eq!(applied(text), expected, "{text}");
        }
    }

    /// As in the reference, this is not the same as an option that is not there.
    #[test]
    fn null_means_the_default_of_ocrmypdf_and_not_the_setting() {
        let settings = Settings {
            output: Output::PdfA1,
            languages: Languages::parse("deu").unwrap(),
            pages: Pages::first(1),
            image_dpi: Some(200),
            rotate_threshold: 50.0,
            colors: Colors::Gray,
            clean: Clean::Final,
            title: Some("A".into()),
            ..Settings::default()
        };
        let expected = Settings {
            deskew: false,
            clean: Clean::None,
            ..Settings::default()
        };
        let new = applied_to(
            &settings,
            r#"{"output_type": null, "language": [], "pages": null, "image_dpi": null,
                "rotate_pages_threshold": null, "color_conversion_strategy": null,
                "deskew": null, "clean": null, "title": null, "author": null, "jobs": null,
                "optimize": null, "max_image_mpixels": null, "unpaper_args": null,
                "invalidate_digital_signatures": null}"#,
        );
        assert_eq!(new, expected);
        assert_eq!(
            applied_to(&settings, r#"{"language": null}"#).languages,
            Languages::default()
        );
    }

    /// With these values, the reference imports nothing. Depaper goes on without
    /// the option.
    #[test]
    fn a_value_without_a_meaning_is_named_and_has_no_effect() {
        for (text, name) in [
            (r#"{"deskew": "maybe"}"#, "deskew"),
            (r#"{"deskew": 2}"#, "deskew"),
            (r#"{"deskew": []}"#, "deskew"),
            (r#"{"optimize": -1}"#, "optimize"),
            (r#"{"optimize": "high"}"#, "optimize"),
            (r#"{"image_dpi": 0}"#, "image_dpi"),
            (r#"{"image_dpi": 200.5}"#, "image_dpi"),
            (r#"{"image_dpi": 9601}"#, "image_dpi"),
            (r#"{"jobs": 500}"#, "jobs"),
            (r#"{"jobs": ""}"#, "jobs"),
            (r#"{"language": "../x"}"#, "language"),
            (r#"{"language": ""}"#, "language"),
            (r#"{"output_type": "none"}"#, "output_type"),
            (r#"{"title": 5}"#, "title"),
            (r#"{"pages": "x"}"#, "pages"),
            (r#"{"pages": [-1]}"#, "pages"),
            (r#"{"max_image_mpixels": "nan"}"#, "max_image_mpixels"),
            (
                r#"{"rotate_pages_threshold": -1}"#,
                "rotate_pages_threshold",
            ),
            (r#"{"unpaper_args": 5}"#, "unpaper_args"),
        ] {
            let (arguments, refusals) = UserArguments::read(text);
            let [refusal] = &refusals[..] else {
                panic!("{text}: {refusals:?}");
            };
            assert_eq!(refusal.option.as_deref(), Some(name), "{text}");
            assert!(!refusal.prevents_save, "{text}");
            let settings = Settings {
                title: Some("A".into()),
                ..Settings::default()
            };
            assert_eq!(arguments.apply(&settings), settings, "{text}");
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
        assert!(refusals.iter().all(|r| r.prevents_save));
        names.sort_unstable();
        assert_eq!(
            names,
            ["ghostscript_x", "output_file", "plugins", "unpaper_args"]
        );
        let unpaper = refusals
            .iter()
            .find(|r| r.option.as_deref() == Some("unpaper_args"));
        assert!(unpaper.unwrap().reason.contains("--black-threshold"));
        assert!(!arguments.apply(&Settings::default()).deskew);
        for text in ["[1]", "5", "abc", "null"] {
            let (arguments, refusals) = UserArguments::read(text);
            assert_eq!(
                (arguments, refusals.len()),
                (UserArguments::default(), 1),
                "{text}"
            );
        }
        for text in ["", "{}"] {
            assert_eq!(UserArguments::read(text), Default::default(), "{text}");
        }
    }
}
