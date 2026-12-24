//! What the saved settings change for the next document.

use std::collections::BTreeMap;

use depaper_processing::{
    ArchiveFiles, Clean, Colors, Languages, Mode, Output, Pages, Settings, SettingsError,
    UserArguments,
};
use serde_json::Value;

use super::fields::LANGUAGE;

/// The saved settings, with the texts of the database.
#[derive(Debug, Default)]
pub struct Saved(pub BTreeMap<String, String>);

impl Saved {
    fn value(&self, name: &str) -> Value {
        let value = self.0.get(name).map(|text| serde_json::from_str(text));
        value.and_then(Result::ok).unwrap_or_default()
    }

    /// An empty text is no value.
    pub(super) fn text(&self, name: &str) -> Option<String> {
        match self.value(name) {
            Value::String(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    }

    /// Zero is no value.
    fn number(&self, name: &str) -> Option<f64> {
        self.value(name).as_f64().filter(|number| *number > 0.0)
    }

    /// `false` is a value like `true`.
    fn boolean(&self, name: &str) -> Option<bool> {
        self.value(name).as_bool()
    }

    /// How the next document is read, and the texts of warnings for the log.
    /// `base` and `arguments` come from the environment. A saved value wins over
    /// both, and saved arguments take the place of all others.
    pub fn over(
        &self,
        base: &Settings,
        arguments: &UserArguments,
    ) -> Result<(Settings, Vec<String>), SettingsError> {
        let mut settings = base.clone();
        let text = |name| self.text(name);
        // An old installation can have a word that Depaper does not know.
        match text("mode").as_deref() {
            Some("auto") => settings.mode = Mode::Auto,
            Some("redo") => settings.mode = Mode::Redo,
            Some("force") => settings.mode = Mode::Force,
            Some("off") => settings.mode = Mode::Off,
            _ => {}
        }
        match text("archive_file_generation").as_deref() {
            Some("auto") => settings.archive_files = ArchiveFiles::Auto,
            Some("always") => settings.archive_files = ArchiveFiles::Always,
            Some("never") => settings.archive_files = ArchiveFiles::Never,
            _ => {}
        }
        match text("output_type").as_deref() {
            Some("pdf") => settings.output = Output::Pdf,
            Some("pdfa-1") => settings.output = Output::PdfA1,
            Some("pdfa" | "pdfa-2") => settings.output = Output::PdfA2,
            Some("pdfa-3") => settings.output = Output::PdfA3,
            _ => {}
        }
        match text("color_conversion_strategy").as_deref() {
            Some("Gray") => settings.colors = Colors::Gray,
            Some(_) => settings.colors = Colors::Unchanged,
            None => {}
        }
        match text("unpaper_clean").as_deref() {
            Some("none") => settings.clean = Clean::None,
            Some("clean") => settings.clean = Clean::Input,
            Some("clean-final") => settings.clean = Clean::Final,
            _ => {}
        }
        if let Some(language) = text(LANGUAGE) {
            settings.languages = Languages::parse(&language).map_err(|error| match error {
                SettingsError::Value { reason, .. } => SettingsError::Value {
                    name: "the OCR language in the application configuration".into(),
                    reason,
                },
                other => other,
            })?;
        }
        if let Some(count) = self.number("pages") {
            settings.pages = Pages::first(count as i64);
        }
        if let Some(density) = self.number("image_dpi") {
            settings.image_dpi = Some(density as u32);
        }
        if let Some(pixels) = self.number("max_image_pixels") {
            settings.max_image_pixels = Some(pixels);
        }
        if let Some(threshold) = self.number("rotate_pages_threshold") {
            settings.rotate_threshold = threshold;
        }
        if let Some(deskew) = self.boolean("deskew") {
            settings.deskew = deskew;
        }
        if let Some(rotate) = self.boolean("rotate_pages") {
            settings.rotate = rotate;
        }
        let saved = self
            .0
            .get("user_args")
            .map(|text| UserArguments::read(text));
        let (saved, refusals) = match saved {
            Some((saved, refusals)) => (Some(saved), refusals),
            None => (None, Vec::new()),
        };
        // The API refuses such an option, but an old installation can have it.
        let warnings = refusals.into_iter().map(|refusal| {
            let option = refusal.option.unwrap_or_else(|| "the text".into());
            let reason = refusal.reason;
            format!(
                "{option} in user_args of the application configuration has no effect: {reason}"
            )
        });
        let settings = saved.as_ref().unwrap_or(arguments).apply(&settings);
        Ok((settings, warnings.collect()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn saved(values: &[(&str, Value)]) -> Saved {
        let values = values.iter();
        Saved(
            values
                .map(|(name, value)| ((*name).into(), value.to_string()))
                .collect(),
        )
    }

    fn base() -> Settings {
        Settings {
            mode: Mode::Redo,
            languages: Languages::parse("deu").unwrap(),
            archive_files: ArchiveFiles::Never,
            output: Output::Pdf,
            colors: Colors::Gray,
            image_dpi: Some(150),
            max_image_pixels: Some(5e6),
            clean: Clean::Final,
            deskew: true,
            rotate: true,
            rotate_threshold: 2.5,
            pages: Pages::first(1),
            ..Settings::default()
        }
    }

    #[test]
    fn a_saved_value_wins_over_the_environment() {
        let saved = saved(&[
            ("mode", json!("force")),
            ("language", json!("fra+eng")),
            ("archive_file_generation", json!("always")),
            ("output_type", json!("pdfa-3")),
            ("color_conversion_strategy", json!("RGB")),
            ("image_dpi", json!(300)),
            ("max_image_pixels", json!(7e6)),
            ("unpaper_clean", json!("none")),
            ("deskew", json!(false)),
            ("rotate_pages", json!(false)),
            ("rotate_pages_threshold", json!(11.5)),
            ("pages", json!(2)),
        ]);
        let expected = Settings {
            mode: Mode::Force,
            languages: Languages::parse("fra+eng").unwrap(),
            archive_files: ArchiveFiles::Always,
            output: Output::PdfA3,
            colors: Colors::Unchanged,
            image_dpi: Some(300),
            max_image_pixels: Some(7e6),
            clean: Clean::None,
            deskew: false,
            rotate: false,
            rotate_threshold: 11.5,
            pages: Pages::first(2),
            ..Settings::default()
        };
        let result = saved.over(&base(), &UserArguments::default());
        assert_eq!(result, Ok((expected, Vec::new())));
    }

    #[test]
    fn an_empty_text_and_zero_are_no_values() {
        let saved = saved(&[
            ("mode", json!("")),
            ("language", json!(" ")),
            ("output_type", json!("other")),
            ("image_dpi", json!(0)),
            ("max_image_pixels", json!(0.0)),
            ("rotate_pages_threshold", json!(0)),
            ("pages", json!(0)),
            ("deskew", json!(null)),
        ]);
        let result = saved.over(&base(), &UserArguments::default());
        assert_eq!(result, Ok((base(), Vec::new())));
    }

    #[test]
    fn saved_arguments_take_the_place_of_the_others() {
        let (environment, _) = UserArguments::read(r#"{"title": "A", "deskew": false}"#);
        let (settings, _) = Saved::default().over(&base(), &environment).unwrap();
        assert_eq!(
            (settings.title.as_deref(), settings.deskew),
            (Some("A"), false)
        );

        // They also win over the setting with the same meaning.
        let saved = saved(&[
            (
                "user_args",
                json!({ "optimize": 0, "pages": "3", "other": 1 }),
            ),
            ("pages", json!(2)),
        ]);
        let (settings, warnings) = saved.over(&base(), &environment).unwrap();
        assert_eq!((settings.title, settings.deskew), (None, true));
        assert_eq!(settings.optimize, 0);
        assert_ne!(settings.pages, Pages::first(2));
        let [warning] = &warnings[..] else {
            panic!("{warnings:?}");
        };
        assert!(
            warning.starts_with("other in user_args of the application"),
            "{warning}"
        );
    }

    #[test]
    fn a_language_that_cannot_exist_is_an_error() {
        let saved = saved(&[("language", json!("../eng"))]);
        let error = saved.over(&base(), &UserArguments::default()).unwrap_err();
        assert!(
            error.to_string().contains("application configuration"),
            "{error}"
        );
    }
}
