//! What the saved settings change for the next document.

use std::collections::BTreeMap;

use depaper_processing::{
    ArchiveFiles, Clean, Colors, Languages, MOST_DPI, Mode, Output, Pages, Settings, SettingsError,
    UserArguments,
};
use serde_json::Value;

use super::fields::LANGUAGE;

/// The saved settings, with the texts of the database.
#[derive(Debug, Default)]
pub struct Saved(pub BTreeMap<String, String>);

/// How the next document is read.
#[derive(Debug, PartialEq)]
pub struct Effect {
    pub settings: Settings,
    /// Texts for the log.
    pub warnings: Vec<String>,
    /// The saved setting that has the limit for the pixels of a picture. Without
    /// it, the limit comes from the environment.
    pub pixels_from: Option<&'static str>,
}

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
    pub(super) fn number(&self, name: &str) -> Option<f64> {
        self.value(name).as_f64().filter(|number| *number != 0.0)
    }

    /// `false` is a value like `true`.
    pub(super) fn boolean(&self, name: &str) -> Option<bool> {
        self.value(name).as_bool()
    }

    /// `base` and `arguments` come from the environment. A saved value wins over
    /// both, and saved arguments take the place of all others. An old installation
    /// can have a value that Depaper does not know. Then the environment counts.
    pub fn over(
        &self,
        base: &Settings,
        arguments: &UserArguments,
    ) -> Result<Effect, SettingsError> {
        let mut settings = base.clone();
        let mut warnings = Vec::new();
        let mut unknown = |name: &str, expected: &str| {
            warnings.push(format!(
                "{name} in the application configuration has no effect, because it must be \
                 {expected}"
            ));
        };
        let text = |name| self.text(name);
        match text("mode").as_deref() {
            Some("auto") => settings.mode = Mode::Auto,
            Some("redo") => settings.mode = Mode::Redo,
            Some("force") => settings.mode = Mode::Force,
            Some("off") => settings.mode = Mode::Off,
            Some(_) => unknown("mode", "auto, redo, force or off"),
            None => {}
        }
        match text("archive_file_generation").as_deref() {
            Some("auto") => settings.archive_files = ArchiveFiles::Auto,
            Some("always") => settings.archive_files = ArchiveFiles::Always,
            Some("never") => settings.archive_files = ArchiveFiles::Never,
            Some(_) => unknown("archive_file_generation", "auto, always or never"),
            None => {}
        }
        match text("output_type").as_deref() {
            Some("pdf") => settings.output = Output::Pdf,
            Some("pdfa-1") => settings.output = Output::PdfA1,
            Some("pdfa" | "pdfa-2") => settings.output = Output::PdfA2,
            Some("pdfa-3") => settings.output = Output::PdfA3,
            Some(_) => unknown("output_type", "pdf, pdfa, pdfa-1, pdfa-2 or pdfa-3"),
            None => {}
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
            Some(_) => unknown("unpaper_clean", "none, clean or clean-final"),
            None => {}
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
        match self.number("pages") {
            Some(count) if count > 0.0 => settings.pages = Pages::first(count as i64),
            Some(_) => unknown("pages", "a number from 0"),
            None => {}
        }
        match self.number("image_dpi") {
            Some(dpi) if (1.0..=f64::from(MOST_DPI)).contains(&dpi) => {
                settings.image_dpi = Some(dpi as u32);
            }
            Some(_) => unknown("image_dpi", &format!("a whole number from 1 to {MOST_DPI}")),
            None => {}
        }
        let rules = &mut settings.barcode_rules;
        if let Some(value) = self.boolean("barcodes_enabled") {
            rules.split = value;
        }
        if let Some(value) = self.text("barcode_string") {
            rules.separator = value;
        }
        if let Some(value) = self.boolean("barcode_retain_split_pages") {
            rules.retain = value;
        }
        if let Some(value) = self.boolean("barcode_enable_asn") {
            rules.asn = value;
        }
        if let Some(value) = self.text("barcode_asn_prefix") {
            rules.prefix = value;
        }
        if let Some(value) = self.boolean("barcode_enable_tag") {
            rules.tags = value;
        }
        if let Some(value) = self.0.get("barcode_tag_mapping") {
            match serde_json::from_str::<Value>(value) {
                Ok(Value::Object(map)) if map.values().all(Value::is_string) => {
                    rules.mapping = value.clone()
                }
                _ => unknown("barcode_tag_mapping", "a JSON object with text values"),
            }
        }
        if let Some(value) = self.boolean("barcode_tag_split") {
            rules.split_tags = value;
        }
        let codes = &mut settings.barcodes;
        if let Some(value) = self.boolean("barcode_store_values") {
            codes.store_values = value;
        }
        if let Some(value) = self.boolean("barcode_enable_tiff_support") {
            codes.tiff = value;
        }
        match self.number("barcode_dpi") {
            Some(dpi) if (1.0..=f64::from(u32::MAX)).contains(&dpi) => codes.dpi = dpi as u32,
            Some(_) => unknown("barcode_dpi", "a positive whole number"),
            None => {}
        }
        match self.number("barcode_max_pages") {
            Some(count) if (0.0..=f64::from(u32::MAX)).contains(&count) => {
                codes.max_pages = count as u32
            }
            Some(_) => unknown("barcode_max_pages", "a whole number from 0"),
            None => {}
        }
        match self.number("barcode_upscale") {
            Some(value) if value.is_finite() && value >= 1.0 => codes.upscale = value,
            Some(_) => unknown("barcode_upscale", "a number from 1"),
            None => {}
        }
        let mut pixels_from = None;
        match self.number("max_image_pixels") {
            Some(pixels) if pixels > 0.0 => {
                settings.max_image_pixels = Some(pixels);
                pixels_from = Some("max_image_pixels");
            }
            Some(_) => unknown("max_image_pixels", "a number from 0"),
            None => {}
        }
        match self.number("rotate_pages_threshold") {
            Some(threshold) if threshold > 0.0 => settings.rotate_threshold = threshold,
            Some(_) => unknown("rotate_pages_threshold", "a number from 0"),
            None => {}
        }
        if let Some(deskew) = self.boolean("deskew") {
            settings.deskew = deskew;
        }
        if let Some(rotate) = self.boolean("rotate_pages") {
            settings.rotate = rotate;
        }
        // The global gate counts places across all workers. The jobs option
        // for one document cannot borrow the places of the other workers.
        let apply = |options: &UserArguments| {
            let mut effect = options.apply(&settings);
            effect.pages_at_once = effect.pages_at_once.min(settings.pages_at_once);
            effect
        };
        let Some(saved) = self.0.get("user_args") else {
            return Ok(Effect {
                settings: apply(arguments),
                warnings,
                pixels_from,
            });
        };
        let (saved, refusals) = UserArguments::read(saved);
        warnings.extend(refusals.into_iter().map(|refusal| {
            let option = refusal.option.unwrap_or_else(|| "the text".into());
            let reason = refusal.reason;
            format!(
                "{option} in user_args of the application configuration has no effect: {reason}"
            )
        }));
        let before = settings.max_image_pixels;
        let settings = apply(&saved);
        if settings.max_image_pixels != before {
            pixels_from = Some("user_args");
        }
        Ok(Effect {
            settings,
            warnings,
            pixels_from,
        })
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
        let effect = Effect {
            settings: expected,
            warnings: Vec::new(),
            pixels_from: Some("max_image_pixels"),
        };
        assert_eq!(result, Ok(effect));
    }

    #[test]
    fn an_empty_text_and_zero_are_no_values() {
        let saved = saved(&[
            ("mode", json!("")),
            ("language", json!(" ")),
            ("output_type", json!(null)),
            ("image_dpi", json!(0)),
            ("max_image_pixels", json!(0.0)),
            ("rotate_pages_threshold", json!(0)),
            ("pages", json!(0)),
            ("deskew", json!(null)),
        ]);
        let result = saved.over(&base(), &UserArguments::default());
        let effect = Effect {
            settings: base(),
            warnings: Vec::new(),
            pixels_from: None,
        };
        assert_eq!(result, Ok(effect));
    }

    #[test]
    fn a_value_that_depaper_does_not_know_has_a_warning() {
        for (name, value) in [
            ("mode", json!("skip")),
            ("archive_file_generation", json!("sometimes")),
            ("output_type", json!("docx")),
            ("unpaper_clean", json!("much")),
            ("pages", json!(-1)),
            ("image_dpi", json!(-1)),
            ("image_dpi", json!(9601)),
            ("image_dpi", json!(i32::MAX)),
            ("max_image_pixels", json!(-0.5)),
            ("rotate_pages_threshold", json!(-2)),
        ] {
            let saved = saved(&[(name, value.clone())]);
            let effect = saved.over(&base(), &UserArguments::default()).unwrap();
            assert_eq!(effect.settings, base(), "{name}: {value}");
            let [warning] = &effect.warnings[..] else {
                panic!("{name}: {value}: {:?}", effect.warnings);
            };
            let start = format!("{name} in the application configuration has no effect");
            assert!(warning.starts_with(&start), "{warning}");
        }
    }

    #[test]
    fn the_limit_for_pixels_can_come_from_the_saved_arguments() {
        let base = Settings::default();
        let arguments = json!({ "max_image_mpixels": 3 });
        let (environment, _) = UserArguments::read(&arguments.to_string());
        let effect = Saved::default().over(&base, &environment).unwrap();
        assert_eq!(effect.settings.max_image_pixels, Some(3e6));
        assert_eq!(effect.pixels_from, None);
        let saved = saved(&[("user_args", arguments)]);
        let effect = saved.over(&base, &UserArguments::default()).unwrap();
        assert_eq!(effect.settings.max_image_pixels, Some(3e6));
        assert_eq!(effect.pixels_from, Some("user_args"));
    }

    #[test]
    fn ocr_jobs_can_use_fewer_pages_but_cannot_take_another_workers_places() {
        let mut settings = base();
        settings.pages_at_once = 2;
        for jobs in [1, 8] {
            let args = json!({ "jobs": jobs });
            let (environment, _) = UserArguments::read(&args.to_string());
            let from_environment = Saved::default().over(&settings, &environment).unwrap();
            let saved = saved(&[("user_args", args)]);
            let from_form = saved.over(&settings, &UserArguments::default()).unwrap();
            for effect in [from_environment, from_form] {
                assert_eq!(effect.settings.pages_at_once, jobs.min(2));
            }
        }
    }

    #[test]
    fn saved_arguments_take_the_place_of_the_others() {
        let (environment, _) = UserArguments::read(r#"{"title": "A", "deskew": false}"#);
        let Effect { settings, .. } = Saved::default().over(&base(), &environment).unwrap();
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
        let effect = saved.over(&base(), &environment).unwrap();
        let Effect {
            settings, warnings, ..
        } = effect;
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
