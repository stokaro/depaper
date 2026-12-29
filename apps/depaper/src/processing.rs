//! How the settings of an installation become those of the crate that reads
//! documents.

use std::path::Path;
use std::time::Duration;

use depaper_config::{
    ArchiveFileGeneration, Cleaning, ColorConversion, MailLayout, OcrMode, OutputType,
};
use depaper_processing::{
    ArchiveFiles, Clean, Colors, Languages, Limits, Mode, Output, Pages, Settings, SettingsError,
    ThumbnailSettings, UserArguments,
};

/// What the processing of documents may use.
pub fn limits(settings: &depaper_config::Settings) -> Limits {
    Limits {
        at_once: settings
            .task_workers
            .saturating_mul(pages_at_once(settings)),
        folder: settings.directories.scratch.clone(),
        time: settings.import.time.unwrap_or(NO_LIMIT),
        ..Limits::default()
    }
}

/// A year.
pub const NO_LIMIT: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// How documents are read, the options from `PAPERLESS_OCR_USER_ARGS` for it, and
/// the texts of warnings for the log. The options are apart, because an
/// administrator can save others in the application configuration.
///
/// # Errors
///
/// A value has the right form and still cannot be used. The start ends, as with
/// every wrong value.
pub fn settings(
    settings: &depaper_config::Settings,
) -> Result<(Settings, UserArguments, Vec<String>), SettingsError> {
    let ocr = &settings.ocr;
    let mut warnings = Vec::new();
    if ocr.language.trim().is_empty() {
        warnings.push("PAPERLESS_OCR_LANGUAGE is empty, so documents are read in English".into());
    }
    let languages = Languages::parse(&ocr.language).map_err(|error| match error {
        SettingsError::Value { reason, .. } => SettingsError::Value {
            name: "PAPERLESS_OCR_LANGUAGE".into(),
            reason,
        },
        other => other,
    })?;
    let (arguments, refusals) = UserArguments::read(&ocr.user_arguments);
    warnings.extend(refusals.into_iter().map(|refusal| {
        let option = refusal.option.unwrap_or_else(|| "the text".into());
        let reason = refusal.reason;
        format!("{option} in PAPERLESS_OCR_USER_ARGS has no effect: {reason}")
    }));
    let settings = Settings {
        barcode_rules: depaper_processing::BarcodeRules {
            split: ocr.barcode_split,
            separator: ocr.barcode_separator.clone(),
            retain: ocr.barcode_retain,
            asn: ocr.barcode_asn,
            prefix: ocr.barcode_prefix.clone(),
            tags: ocr.barcode_tags,
            mapping: ocr.barcode_mapping.clone(),
            split_tags: ocr.barcode_split_tags,
        },
        barcodes: depaper_processing::BarcodeSettings {
            store_values: ocr.store_barcodes,
            tiff: ocr.barcode_tiff,
            dpi: ocr.barcode_dpi,
            max_pages: ocr.barcode_max_pages,
            upscale: ocr.barcode_upscale,
            pixels: None,
            input_pixels: input_pixels(settings),
        },
        mode: match ocr.mode {
            OcrMode::Auto => Mode::Auto,
            OcrMode::Redo => Mode::Redo,
            OcrMode::Force => Mode::Force,
            OcrMode::Off => Mode::Off,
        },
        languages,
        archive_files: match ocr.archive_files {
            ArchiveFileGeneration::Auto => ArchiveFiles::Auto,
            ArchiveFileGeneration::Always => ArchiveFiles::Always,
            ArchiveFileGeneration::Never => ArchiveFiles::Never,
        },
        output: match ocr.output_type {
            OutputType::Pdf => Output::Pdf,
            OutputType::PdfA1 => Output::PdfA1,
            OutputType::PdfA | OutputType::PdfA2 => Output::PdfA2,
            OutputType::PdfA3 => Output::PdfA3,
        },
        colors: match ocr.colors {
            ColorConversion::Gray => Colors::Gray,
            ColorConversion::Rgb
            | ColorConversion::LeaveUnchanged
            | ColorConversion::DeviceIndependent
            | ColorConversion::Cmyk => Colors::Unchanged,
        },
        image_dpi: ocr.image_dpi.map(Into::into),
        max_image_pixels: ocr.max_image_pixels,
        input_pixels: input_pixels(settings),
        clean: match ocr.cleaning {
            Cleaning::None => Clean::None,
            Cleaning::Clean => Clean::Input,
            Cleaning::CleanFinal => Clean::Final,
        },
        deskew: ocr.deskew,
        rotate: ocr.rotate,
        rotate_threshold: ocr.rotate_threshold,
        pages: Pages::first(ocr.pages),
        pages_at_once: pages_at_once(settings),
        ..Settings::default()
    };
    Ok((settings, arguments, warnings))
}

fn input_pixels(settings: &depaper_config::Settings) -> Option<u64> {
    let pixels = settings.max_image_pixels.unwrap_or(100_000_000);
    u64::try_from(pixels).ok().filter(|limit| *limit > 0)
}

/// How thumbnails are drawn, and perhaps a warning. No font is worth a server
/// that does not start.
pub fn thumbnails(settings: &depaper_config::Settings) -> (ThumbnailSettings, Option<String>) {
    let chosen = settings.thumbnail_font.as_deref();
    // The place that the documentation names. Users mount their font there.
    let font = chosen.unwrap_or(Path::new(USUAL_FONT));
    let (font, warning) = match ThumbnailSettings::check_font(font) {
        Ok(()) => (Some(font.into()), None),
        Err(error) => (None, chosen.map(|_| error)),
    };
    let warning = warning.map(|error| {
        format!("{error}; the thumbnails of text files get the font that Depaper has itself")
    });
    let thumbnails = ThumbnailSettings {
        pixels: input_pixels(settings),
        font,
    };
    (thumbnails, warning)
}

// These two crates do not know each other.
const _: () = assert!(depaper_config::MOST_DPI == depaper_processing::MOST_DPI);

const USUAL_FONT: &str = "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf";

fn pages_at_once(settings: &depaper_config::Settings) -> usize {
    match settings.threads_per_worker {
        Some(count) if count > 0 => count as usize,
        _ => {
            let cpus = std::thread::available_parallelism().map_or(1, usize::from);
            (cpus / settings.task_workers).max(1)
        }
    }
}

/// The pages of a mail for the number that the administrator chose.
pub fn mail_layout(layout: MailLayout) -> depaper_processing::MailLayout {
    use depaper_processing::MailLayout as Pages;
    match layout {
        MailLayout::HeaderFirst => Pages::HeaderFirst,
        MailLayout::HtmlFirst => Pages::HtmlFirst,
        MailLayout::OnlyHtml => Pages::OnlyHtml,
        MailLayout::OnlyHeader => Pages::OnlyHeader,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(variables: &[(&str, &str)]) -> Result<(Settings, Vec<String>), SettingsError> {
        let variables = variables
            .iter()
            .map(|(name, value)| (name.into(), value.into()));
        let settings = depaper_config::load(variables).settings.unwrap();
        let (settings, arguments, warnings) = super::settings(&settings)?;
        Ok((arguments.apply(&settings), warnings))
    }

    #[test]
    fn read_barcode_routing_independently_of_storage() {
        let mapping = r#"{"INV-(.*)":"\\1",".*":"other"}"#;
        let (settings, warnings) = read(&[
            ("PAPERLESS_CONSUMER_ENABLE_BARCODES", "true"),
            ("PAPERLESS_CONSUMER_BARCODE_STRING", "STOP"),
            ("PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES", "true"),
            ("PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE", "true"),
            ("PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX", "No."),
            ("PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE", "true"),
            ("PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING", mapping),
            ("PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT", "true"),
        ])
        .unwrap();
        assert!(warnings.is_empty());
        assert!(!settings.barcodes.store_values);
        let rules = settings.barcode_rules;
        assert!(rules.split && rules.retain && rules.asn && rules.tags && rules.split_tags);
        assert_eq!(rules.separator, "STOP");
        assert_eq!(rules.prefix, "No.");
        assert_eq!(rules.mapping, mapping);
        for value in ["{", "[]", r#"{"a":1}"#] {
            let findings = depaper_config::load([(
                "PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING".into(),
                value.into(),
            )]);
            assert!(findings.settings.is_err());
        }
    }

    #[test]
    fn workers_share_the_cpus_and_each_document_has_its_own_page_limit() {
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        for (workers, threads, places, pages) in [
            ("1", "0", 1, cpus),
            ("2", "0", 2, (cpus / 2).max(1)),
            ("2", "1", 2, 1),
            ("3", "4", 3, 4),
            ("0", "0", 1, cpus),
        ] {
            let settings = depaper_config::load([
                ("PAPERLESS_TASK_WORKERS".into(), workers.into()),
                ("PAPERLESS_THREADS_PER_WORKER".into(), threads.into()),
            ])
            .settings
            .unwrap();
            assert_eq!(crate::imports::limits(&settings).at_once, places);
            assert_eq!(pages_at_once(&settings), pages);
            let limits = limits(&settings);
            assert_eq!(limits.at_once, places * pages);
            assert_eq!(limits.short_at_once, 2);
        }
    }

    #[test]
    fn input_pixels_do_not_follow_the_ocr_limit() {
        for (limit, expected) in [("42000", Some(42_000)), ("0", None)] {
            let (settings, _) = read(&[
                ("PAPERLESS_MAX_IMAGE_PIXELS", limit),
                ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "0"),
            ])
            .unwrap();
            assert_eq!(settings.input_pixels, expected);
            assert_eq!(settings.barcodes.input_pixels, expected);
            assert_eq!(settings.pixel_limit(), None);
        }
    }

    #[test]
    fn barcode_values_do_not_need_splitting_or_ocr() {
        let (settings, warnings) = read(&[
            ("PAPERLESS_CONSUMER_STORE_BARCODE_VALUES", "true"),
            ("PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT", "true"),
            ("PAPERLESS_CONSUMER_BARCODE_DPI", "200"),
            ("PAPERLESS_CONSUMER_BARCODE_UPSCALE", "1.5"),
            ("PAPERLESS_CONSUMER_BARCODE_MAX_PAGES", "3"),
        ])
        .unwrap();
        assert!(warnings.is_empty());
        assert!(settings.barcodes.store_values);
        assert!(settings.barcodes.tiff);
        assert_eq!(settings.barcodes.dpi, 200);
        assert_eq!(settings.barcodes.upscale, 1.5);
        assert_eq!(settings.barcodes.max_pages, 3);
    }

    #[test]
    fn an_installation_without_settings_reads_documents_with_the_defaults() {
        let (settings, warnings) = read(&[]).unwrap();
        let expected = Settings {
            pages_at_once: settings.pages_at_once,
            ..Settings::default()
        };
        assert_eq!(settings, expected);
        assert_eq!(warnings, [""; 0]);
    }

    #[test]
    fn each_setting_arrives() {
        let (settings, warnings) = read(&[
            ("PAPERLESS_OCR_MODE", "redo"),
            ("PAPERLESS_OCR_LANGUAGE", "deu+chi_sim"),
            ("PAPERLESS_ARCHIVE_FILE_GENERATION", "never"),
            ("PAPERLESS_OCR_OUTPUT_TYPE", "pdfa-3"),
            ("PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY", "Gray"),
            ("PAPERLESS_OCR_IMAGE_DPI", "150"),
            ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "5e6"),
            ("PAPERLESS_OCR_CLEAN", "clean-final"),
            ("PAPERLESS_OCR_DESKEW", "no"),
            ("PAPERLESS_OCR_ROTATE_PAGES", "false"),
            ("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD", "2.5"),
            ("PAPERLESS_OCR_PAGES", "3"),
            ("PAPERLESS_THREADS_PER_WORKER", "4"),
        ])
        .unwrap();
        let expected = Settings {
            mode: Mode::Redo,
            languages: Languages::parse("deu+chi_sim").unwrap(),
            archive_files: ArchiveFiles::Never,
            output: Output::PdfA3,
            colors: Colors::Gray,
            image_dpi: Some(150),
            max_image_pixels: Some(5e6),
            clean: Clean::Final,
            deskew: false,
            rotate: false,
            rotate_threshold: 2.5,
            pages: Pages::first(3),
            pages_at_once: 4,
            ..Settings::default()
        };
        assert_eq!(settings, expected);
        assert_eq!(warnings, [""; 0]);
    }

    #[test]
    fn more_options_win_and_an_unknown_one_is_a_warning() {
        let (settings, warnings) = read(&[
            ("PAPERLESS_OCR_DESKEW", "true"),
            (
                "PAPERLESS_OCR_USER_ARGS",
                r#"{"deskew": false, "title": "A", "output_file": "/tmp/x"}"#,
            ),
        ])
        .unwrap();
        assert!(!settings.deskew);
        assert_eq!(settings.title.as_deref(), Some("A"));
        assert_eq!(
            warnings,
            ["output_file in PAPERLESS_OCR_USER_ARGS has no effect: the server chooses the files"]
        );
    }

    /// The reference starts with these values.
    #[test]
    fn a_wrong_value_of_an_option_is_a_warning() {
        for (text, start) in [
            (
                r#"{"deskew": "maybe", "title": "A"}"#,
                "deskew in PAPERLESS_OCR_USER_ARGS has no effect: ",
            ),
            (
                "[1]",
                "the text in PAPERLESS_OCR_USER_ARGS has no effect: it must be a JSON object",
            ),
            (
                "null",
                "the text in PAPERLESS_OCR_USER_ARGS has no effect: it must be a JSON object",
            ),
        ] {
            let (settings, warnings) = read(&[("PAPERLESS_OCR_USER_ARGS", text)]).unwrap();
            let [warning] = &warnings[..] else {
                panic!("{warnings:?}");
            };
            assert!(warning.starts_with(start), "{warning}");
            assert!(settings.deskew);
            assert_eq!(settings.title.is_some(), text.contains("title"));
        }
    }

    #[test]
    fn a_language_that_cannot_exist_is_an_error_and_an_empty_one_a_warning() {
        let error = read(&[("PAPERLESS_OCR_LANGUAGE", "../eng")]).unwrap_err();
        assert!(
            error.to_string().starts_with("PAPERLESS_OCR_LANGUAGE: "),
            "{error}"
        );
        let (settings, warnings) = read(&[("PAPERLESS_OCR_LANGUAGE", "")]).unwrap();
        assert_eq!(settings.languages, Languages::default());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }
}
