//! Which value of a setting counts now, and where it comes from.

use std::collections::BTreeMap;

use depaper_processing::{
    ArchiveFiles, Clean, Colors, Mode, Output, Pages, Settings, UserArguments,
};
use serde_json::{Value, json};

use super::fields::{CONFIGURATION, Form, LANGUAGE, has_effect, variable};
use super::{Saved, right};
use crate::{Action, Actor, Error, Imports};

const ARGUMENTS: &str = "user_args";

/// A valid empty object and a mix of usable and refused options both count as configured.
pub fn rejects_all_options(text: &str) -> bool {
    let (options, refused) = UserArguments::read(text);
    !refused.is_empty() && options == UserArguments::default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueSource {
    /// An administrator has saved it.
    Configuration,
    Environment,
    Default,
    /// The options in `user_args` win over the single settings.
    Arguments,
}

/// The setting as the next document or the next page gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct InUse {
    pub source: ValueSource,
    /// Nothing for a value that nobody may read here, or that does not exist.
    pub value: Value,
}

/// Both views come from one database read, even if another administrator saves changes.
pub struct ConfigurationSnapshot {
    pub values: Vec<(&'static str, Value)>,
    pub in_use: BTreeMap<&'static str, InUse>,
    pub remote_ocr_inactive: Option<&'static str>,
}

impl Imports {
    /// The settings that have an effect. `is_set` says whether a variable is set outside.
    pub async fn configuration_in_use(
        &self,
        actor: &Actor,
        is_set: impl Fn(&str) -> bool,
    ) -> Result<ConfigurationSnapshot, Error> {
        actor.require(right(Action::View))?;
        let saved = self.archive().saved_configuration().await?;
        let settings = self.settings();
        let mut in_use = saved.in_use(&settings.processing, &settings.arguments, &is_set);
        let choice = self.remote_reading(&saved);
        in_use.extend(saved.ocr_values(
            &settings.remote_ocr,
            choice.mode(),
            is_set("PAPERLESS_REMOTE_OCR_MODE"),
        ));
        Ok(ConfigurationSnapshot {
            values: saved.shown(),
            in_use,
            remote_ocr_inactive: choice.service.err(),
        })
    }
}

impl Saved {
    pub(super) fn shown(&self) -> Vec<(&'static str, Value)> {
        CONFIGURATION
            .map(|(name, form)| {
                let stored = self.0.get(name);
                (name, stored.map_or(Value::Null, |text| form.shown(text)))
            })
            .into()
    }

    /// `base` and `arguments` come from the environment, see [`Saved::over`].
    fn in_use(
        &self,
        base: &Settings,
        arguments: &UserArguments,
        is_set: impl Fn(&str) -> bool,
    ) -> BTreeMap<&'static str, InUse> {
        let mut own = Saved(self.0.clone());
        // An old installation can have a language that nobody can use. Each import fails with
        // it then, so it is the one that counts.
        let mut unusable = None;
        if own.over(base, arguments).is_err() {
            own.0.remove(LANGUAGE);
            unusable = self.text(LANGUAGE);
        }
        let effect = own.over(base, arguments);
        let settings = effect.map_or_else(|_| base.clone(), |effect| effect.settings);
        let last = shown(&settings);
        let saved_options = self
            .0
            .get(ARGUMENTS)
            .map(|text| UserArguments::read(text).0);
        let options = saved_options.as_ref().unwrap_or(arguments);

        let of_document = |name: &'static str| {
            let saved = self.counts(name, base);
            let by_option = match name {
                "mode" => ["skip_text", "redo_ocr", "force_ocr"]
                    .iter()
                    .any(|key| options.sets(key)),
                // An explicit limit always wins, even zero in the environment.
                "max_image_pixels" => {
                    !saved && base.max_image_pixels.is_none() && options.sets("max_image_mpixels")
                }
                // Cleaning the input leaves a final cleanup in place. Turning off final
                // cleanup leaves an unprocessed page alone.
                "unpaper_clean" => {
                    (options.sets("clean") && settings.clean != Clean::Final)
                        || (options.sets("clean_final") && settings.clean != Clean::None)
                }
                _ => options.sets(name),
            };
            let source = if by_option && settings.mode != Mode::Off {
                ValueSource::Arguments
            } else if saved {
                ValueSource::Configuration
            } else if is_set(&variable(name)) {
                ValueSource::Environment
            } else {
                ValueSource::Default
            };
            let value = last.get(name).cloned().unwrap_or_default();
            InUse { source, value }
        };
        let names = CONFIGURATION
            .iter()
            .filter(|(name, _)| has_effect(name) && !name.starts_with("remote_ocr_"));
        let mut found: BTreeMap<_, _> = names.map(|(name, _)| (*name, of_document(name))).collect();
        if let (Some(language), Some(found)) = (unusable, found.get_mut(LANGUAGE)) {
            *found = InUse {
                source: ValueSource::Configuration,
                value: language.into(),
            };
        }
        found
    }

    /// Whether the saved value of this setting is one that Depaper uses.
    fn counts(&self, name: &str, base: &Settings) -> bool {
        let Some(text) = self.0.get(name) else {
            return false;
        };
        // They take the place of all others, also if one of them is wrong.
        if name == ARGUMENTS {
            return true;
        }
        let form = CONFIGURATION.iter().find(|(known, _)| *known == name);
        let has_value = match form {
            Some((_, Form::Mapping)) => self.0.contains_key(name),
            Some((_, Form::Boolean)) => self.boolean(name).is_some(),
            Some((_, Form::Count { .. } | Form::Decimal { .. })) => self.number(name).is_some(),
            _ => self.text(name).is_some(),
        };
        let alone = Saved(BTreeMap::from([(name.into(), text.clone())]));
        let effect = alone.over(base, &UserArguments::default());
        has_value && effect.is_ok_and(|effect| effect.warnings.is_empty())
    }
}

/// The values in the words of the API. The others are not about documents.
fn shown(settings: &Settings) -> BTreeMap<&'static str, Value> {
    BTreeMap::from([
        (
            "barcode_store_values",
            json!(settings.barcodes.store_values),
        ),
        ("barcodes_enabled", json!(settings.barcode_rules.split)),
        ("barcode_string", json!(settings.barcode_rules.separator)),
        (
            "barcode_retain_split_pages",
            json!(settings.barcode_rules.retain),
        ),
        ("barcode_enable_asn", json!(settings.barcode_rules.asn)),
        ("barcode_asn_prefix", json!(settings.barcode_rules.prefix)),
        ("barcode_enable_tag", json!(settings.barcode_rules.tags)),
        ("barcode_tag_mapping", json!(settings.barcode_rules.mapping)),
        (
            "barcode_tag_split",
            json!(settings.barcode_rules.split_tags),
        ),
        ("barcode_enable_tiff_support", json!(settings.barcodes.tiff)),
        ("barcode_max_pages", json!(settings.barcodes.max_pages)),
        ("barcode_dpi", json!(settings.barcodes.dpi)),
        ("barcode_upscale", json!(settings.barcodes.upscale)),
        (
            "mode",
            json!(match settings.mode {
                Mode::Auto => "auto",
                Mode::Redo => "redo",
                Mode::Force => "force",
                Mode::Off => "off",
            }),
        ),
        (
            "archive_file_generation",
            json!(match settings.archive_files {
                ArchiveFiles::Auto => "auto",
                ArchiveFiles::Always => "always",
                ArchiveFiles::Never => "never",
            }),
        ),
        (
            "output_type",
            json!(match settings.output {
                Output::Pdf => "pdf",
                Output::PdfA1 => "pdfa-1",
                Output::PdfA2 => "pdfa-2",
                Output::PdfA3 => "pdfa-3",
            }),
        ),
        (
            "color_conversion_strategy",
            json!(match settings.colors {
                Colors::Unchanged => "LeaveColorUnchanged",
                Colors::Gray => "Gray",
            }),
        ),
        (
            "unpaper_clean",
            json!(match settings.clean {
                Clean::None => "none",
                Clean::Input => "clean",
                Clean::Final => "clean-final",
            }),
        ),
        (LANGUAGE, json!(settings.languages.joined())),
        (
            "pages",
            match settings.pages.count() {
                Some(count) => json!(count),
                None if settings.pages == Pages::all() => Value::Null,
                None => json!(settings.pages.ranges()),
            },
        ),
        ("image_dpi", json!(settings.image_dpi)),
        (
            "max_image_pixels",
            json!(settings.pixel_limit().unwrap_or(0)),
        ),
        ("rotate_pages", json!(settings.rotate)),
        ("rotate_pages_threshold", json!(settings.rotate_threshold)),
        ("deskew", json!(settings.deskew)),
    ])
}

#[cfg(test)]
mod tests {
    use super::ValueSource::{Arguments, Configuration, Default as Usual, Environment};
    use super::*;
    use depaper_processing::Languages;

    fn saved(values: &[(&str, Value)]) -> Saved {
        let values = values.iter();
        Saved(
            values
                .map(|(name, value)| ((*name).into(), value.to_string()))
                .collect(),
        )
    }

    /// The environment has the languages and the mode.
    fn in_use(saved: &Saved, arguments: &str) -> BTreeMap<&'static str, InUse> {
        let base = Settings {
            languages: Languages::parse("deu+eng").unwrap(),
            mode: Mode::Redo,
            ..Settings::default()
        };
        let set =
            ["OCR_LANGUAGE", "OCR_MODE", "OCR_IMAGE_DPI"].map(|name| format!("PAPERLESS_{name}"));
        let is_set = |name: &str| set.iter().any(|one| one == name);
        let (arguments, _) = UserArguments::read(arguments);
        saved.in_use(&base, &arguments, is_set)
    }

    fn check(found: &BTreeMap<&str, InUse>, name: &str, source: ValueSource, value: Value) {
        assert_eq!(found[name], InUse { source, value }, "{name}");
    }

    #[test]
    fn a_saved_value_wins_over_the_environment_and_that_over_the_default() {
        let found = in_use(
            &saved(&[("language", json!("fra")), ("deskew", json!(false))]),
            "",
        );
        check(&found, "language", Configuration, json!("fra"));
        check(&found, "mode", Environment, json!("redo"));
        check(&found, "deskew", Configuration, json!(false));
        check(&found, "rotate_pages", Usual, json!(true));
        check(&found, "pages", Usual, Value::Null);
        check(&found, "max_image_pixels", Usual, json!(100_000_000));
        // The same value as the default is saved all the same.
        let found = in_use(&saved(&[("rotate_pages", json!(true))]), "");
        check(&found, "rotate_pages", Configuration, json!(true));
    }

    #[test]
    fn a_saved_value_that_nobody_can_use_does_not_count() {
        let of_old_version = [("mode", json!("skip_noarchive")), ("pages", json!(0))];
        let found = in_use(&saved(&of_old_version), "");
        check(&found, "mode", Environment, json!("redo"));
        check(&found, "pages", Usual, Value::Null);
        // Each import of a scan fails with this one. So it counts.
        let found = in_use(&saved(&[("language", json!("deu eng"))]), "");
        check(&found, "language", Configuration, json!("deu eng"));
        check(&found, "mode", Environment, json!("redo"));
    }

    #[test]
    fn options_win_over_single_settings_and_nobody_reads_them() {
        let options = r#"{"language": "ita", "deskew": false, "jobs": 2}"#;
        let from_outside = in_use(&saved(&[("language", json!("fra"))]), options);
        check(&from_outside, "language", Arguments, json!("ita"));
        check(&from_outside, "deskew", Arguments, json!(false));
        // They also win if both say the same.
        let same = in_use(&saved(&[("language", json!("ita"))]), options);
        check(&same, "language", Arguments, json!("ita"));
        // Saved options take the place of all others.
        let found = in_use(
            &saved(&[("user_args", json!({ "deskew": false }))]),
            options,
        );
        check(&found, "language", Environment, json!("deu+eng"));
        check(&found, "deskew", Arguments, json!(false));
        check(&found, "user_args", Configuration, Value::Null);
    }

    #[test]
    fn image_options_only_win_without_an_explicit_pixel_limit() {
        let args = r#"{"max_image_mpixels":3}"#;
        check(
            &in_use(&saved(&[]), args),
            "max_image_pixels",
            Arguments,
            json!(3_000_000),
        );
        let own = saved(&[("max_image_pixels", json!(5_000_000))]);
        check(
            &in_use(&own, args),
            "max_image_pixels",
            Configuration,
            json!(5_000_000),
        );
        let base = Settings {
            max_image_pixels: Some(0.0),
            ..Settings::default()
        };
        let values = saved(&[]).in_use(&base, &UserArguments::read(args).0, |_| true);
        check(&values, "max_image_pixels", Environment, json!(0));
    }

    #[test]
    fn cleaning_options_can_change_the_saved_level() {
        let own = saved(&[("unpaper_clean", json!("none"))]);
        let found = in_use(&own, r#"{"clean": true, "force_ocr": false}"#);
        check(&found, "unpaper_clean", Arguments, json!("clean"));
        check(&found, "mode", Environment, json!("redo"));
        let own = saved(&[("unpaper_clean", json!("clean-final"))]);
        let found = in_use(&own, r#"{"clean_final":false}"#);
        check(&found, "unpaper_clean", Arguments, json!("clean"));
    }

    #[test]
    fn a_page_number_in_text_is_different_from_a_page_count() {
        for (pages, expected) in [
            (json!("3"), json!("3")),
            (json!(3), json!(3)),
            (json!([0, 3]), json!("1,4")),
            (json!("1-3, 7,9-"), json!("1-3,7,9-")),
            (json!("1-"), Value::Null),
        ] {
            let args = json!({"pages": pages}).to_string();
            check(&in_use(&saved(&[]), &args), "pages", Arguments, expected);
        }
    }

    #[test]
    fn each_setting_has_a_variable_of_its_own() {
        let names = CONFIGURATION.map(|(name, _)| variable(name));
        let different: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(different.len(), names.len());
        assert_eq!(variable("language"), "PAPERLESS_OCR_LANGUAGE");
        assert_eq!(variable("unpaper_clean"), "PAPERLESS_OCR_CLEAN");
        assert_eq!(variable("llm_api_key"), "PAPERLESS_AI_LLM_API_KEY");
        assert_eq!(variable("barcode_dpi"), "PAPERLESS_CONSUMER_BARCODE_DPI");
        assert_eq!(variable("remote_ocr_mode"), "PAPERLESS_REMOTE_OCR_MODE");
    }
}
