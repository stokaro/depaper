//! Pictures and photos as documents, and pictures of pages.

use depaper_processing::{
    ArchiveFiles, Clean, Error, FileError, Mode, Output, Preview, Processed, Source, Stop,
};

use crate::common::*;

fn page_size(processed: &Processed) -> (f64, f64) {
    let page = &see(processed.archive.as_ref().unwrap()).pages[0];
    (page.width, page.height)
}

fn assert_size(processed: &Processed, (width, height): (f64, f64)) {
    let size = page_size(processed);
    assert_near(size.0, width, 0.6);
    assert_near(size.1, height, 0.6);
}

#[test]
fn the_resolution_gives_the_size_of_the_page() {
    let processed = process("page.png", |_| {});
    assert_size(&processed, (595.0, 842.0));
    assert!(found(words(&sample("page.png").facts), &processed.text) > 0.97);
    // It says no resolution, so the page has the width of A4.
    assert_size(&process("page-no-resolution.png", |_| {}), (595.0, 842.0));
    let with_dpi = |name, mode| {
        process(name, |settings| {
            settings.image_dpi = Some(300);
            settings.mode = mode;
        })
    };
    assert_size(
        &with_dpi("page-no-resolution.png", Mode::Auto),
        (298.0, 421.0),
    );
    assert_size(&with_dpi("page.png", Mode::Auto), (595.0, 842.0));
    assert_size(&with_dpi("page.png", Mode::Off), (298.0, 421.0));
}

#[test]
fn a_very_low_resolution_gives_a_warning() {
    let processed = process("page-no-resolution.png", |settings| {
        settings.image_dpi = Some(60)
    });
    let warnings = &processed.report.pages[0].warnings;
    assert!(
        warnings.iter().any(|warning| warning.contains("60 dpi")),
        "{warnings:?}"
    );
}

#[test]
fn each_frame_of_a_tiff_file_is_a_page() {
    let processed = process("pages.tif", |_| {});
    let archive = assert_archive(&processed, Output::PdfA2);
    let facts = &sample("pages.tif").facts;
    assert_eq!(see(&archive).pages.len(), facts.pages.len());
    assert_eq!((facts.pages.len(), processed.page_count), (3, None));
    assert!(
        found(words(facts), &processed.text) > 0.97,
        "{}",
        processed.text
    );
}

#[test]
fn a_photo_stands_upright() {
    let processed = process("photo-turned.jpg", |_| {});
    let facts = &sample("photo-turned.jpg").facts;
    assert!(
        found(words(facts), &processed.text) > 0.95,
        "{}",
        processed.text
    );
    let page = &facts.pages[0];
    assert!(page.height > page.width);
    assert_size(&processed, (page.width.into(), page.height.into()));
}

#[test]
fn each_format_has_text_and_an_archive_file() {
    let names = depaper_test_documents::names();
    for name in names.filter(|name| name.starts_with("page") && !name.ends_with("e.png")) {
        let facts = &sample(name).facts;
        if ["page-arabic.png", "page-hebrew.png"].contains(&name) {
            continue;
        }
        let processed = process(name, |_| {});
        assert!(
            found(words(facts), &processed.text) > 0.95,
            "{name}: {}",
            processed.text
        );
        assert!(processed.archive.is_some(), "{name}");
    }
}

#[test]
fn the_colors_of_a_profile_survive() {
    // The profile exchanges red and green. The box is red in the numbers.
    let processed = process("photo-profile.jpg", |_| {});
    let archive = assert_archive(&processed, Output::PdfA2);
    let page = &draw(&archive, 72, false)[0];
    let at = (740 * page.width + 150) * 3;
    let [red, green, blue] = page.pixels[at..at + 3] else {
        unreachable!()
    };
    assert!(green > 180 && red < 60 && blue < 60, "{red} {green} {blue}");
}

#[test]
fn cmyk_colors_without_a_profile_are_refused() {
    let error = try_process("picture-cmyk.jpg", |_| {}).unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::ColorsNotKnown)),
        "{error}"
    );
    assert!(error.to_string().contains("CMYK"), "{error}");
}

#[test]
fn too_many_pixels_stop_the_import_and_leave_nothing() {
    let place = folder("pixels");
    let processing = processing(|_, limits| limits.folder.clone_from(&place));
    let process = |name, limit: f64| {
        let settings = settings(|settings| {
            always(settings);
            settings.max_image_pixels = Some(limit);
        });
        processing.process(
            &sample(name).file,
            source(name),
            &settings,
            &Stop::default(),
        )
    };
    for name in ["page.png", "scan-gray.pdf"] {
        let error = process(name, 100_000.0).unwrap_err();
        let is_right = matches!(
            error,
            Error::File(FileError::PictureTooLarge { limit: 100_000, .. })
        );
        assert!(is_right, "{name}: {error}");
        assert!(error.to_string().contains("100000"), "{error}");
        assert_eq!(std::fs::read_dir(&place).unwrap().count(), 0, "{name}");
    }
    // Up to twice the limit there is only a warning.
    let processed = process("page.png", 1_500_000.0).unwrap();
    let report = processed.report.to_string();
    assert!(
        report.contains("more than the limit of 1500000"),
        "{report}"
    );
    assert!(
        process("page.png", 0.0)
            .unwrap()
            .report
            .to_string()
            .is_empty()
    );
}

#[test]
fn without_recognition_and_archive_file_a_picture_has_no_text() {
    let processed = process("page.png", |settings| {
        settings.mode = Mode::Off;
        settings.archive_files = ArchiveFiles::Never;
    });
    assert!(processed.text.is_empty() && processed.archive.is_none());
}

#[test]
fn a_scan_without_text_is_read_again_when_it_is_level() {
    let slip = |mode, deskew| {
        process("scan-tilted-slip.pdf", |settings| {
            settings.mode = mode;
            settings.deskew = deskew;
        })
    };
    assert_eq!(slip(Mode::Redo, false).text, "");
    let expected = slip(Mode::Force, true);
    assert!(expected.text.contains("the two lamps"), "{}", expected.text);
    let again = slip(Mode::Redo, true);
    assert_eq!(again.text, expected.text);
    let page = &again.report.pages[0];
    assert!(page.leveled.is_some_and(|tilt| tilt > 5.0), "{page:?}");
    assert_eq!(page.picture.as_deref(), Some("it was not level"));
    let archive = see(again.archive.as_ref().unwrap()).text;
    assert!(archive.contains("lamps"), "{archive}");

    // An empty sheet stays as it was.
    let empty = process("scan-empty.pdf", |settings| settings.mode = Mode::Redo);
    assert_eq!((&*empty.text, &empty.report.pages[0].picture), ("", &None));
}

#[test]
fn a_tilted_page_is_leveled_and_dots_are_removed() {
    let processed = process("scan-tilted.pdf", |_| {});
    let page = &processed.report.pages[0];
    assert!(
        page.leveled.is_some_and(|tilt| tilt.abs() > 1.0),
        "{page:?}"
    );
    let processed = process("scan-tilted.pdf", |settings| settings.deskew = false);
    assert_eq!(processed.report.pages[0].picture, None);

    // `redo` keeps the page as it is, unless there is no text without it.
    let processed = process("scan-tilted.pdf", |settings| settings.mode = Mode::Redo);
    assert_eq!(processed.report.pages[0].picture, None);

    let dark = |processed: &Processed| {
        let pages = draw(processed.archive.as_ref().unwrap(), 150, true);
        pages[0].pixels.iter().filter(|pixel| **pixel < 100).count()
    };
    let dirty = process("scan-noisy.pdf", |_| {});
    let clean = process("scan-noisy.pdf", |settings| settings.clean = Clean::Final);
    assert!(!dirty.report.pages[0].is_cleaned && clean.report.pages[0].is_cleaned);
    assert!(
        dark(&clean) < dark(&dirty),
        "{} and {}",
        dark(&clean),
        dark(&dirty)
    );
    assert!(found(words(&sample("scan-noisy.pdf").facts), &clean.text) > 0.9);
}

/// The resolution says that the letters are half as large as usual. Their points
/// are not dirt.
#[test]
fn the_points_of_small_letters_stay() {
    let name = "page-no-resolution.png";
    let processed = process(name, |settings| settings.image_dpi = Some(300));
    let share = found(words(&sample(name).facts), &processed.text);
    assert!(share > 0.99, "{share}: {}", processed.text);
}

#[test]
fn a_turned_scan_is_turned_back_unless_the_settings_forbid_it() {
    let processed = process("scan-turned.pdf", |_| {});
    let turns: Vec<_> = processed
        .report
        .pages
        .iter()
        .map(|page| page.turned)
        .collect();
    assert_eq!(turns, [0, 270, 180, 90]);
    let processed = process("scan-turned.pdf", |settings| settings.rotate = false);
    assert!(processed.report.pages.iter().all(|page| page.turned == 0));
}

#[test]
fn a_preview_has_the_shape_of_the_page() {
    let preview = |name: &str, page, pixels| {
        let preview = Preview {
            page,
            width: 500,
            height: 5000,
            pixels,
        };
        let sample = sample(
            depaper_test_documents::names()
                .find(|known| *known == name)
                .unwrap(),
        );
        PROCESSING.picture(&sample.file, source(name), preview, &Stop::default())
    };
    for name in [
        "text.pdf",
        "photo-turned.jpg",
        "damaged-table.pdf",
        "odd-plan.pdf",
    ] {
        let picture = preview(name, 0, None).unwrap();
        let page = &sample(
            depaper_test_documents::names()
                .find(|known| *known == name)
                .unwrap(),
        )
        .facts
        .pages[0];
        assert_eq!(picture.width, 500, "{name}");
        let shape = f64::from(picture.height) / f64::from(picture.width);
        assert_near(shape, f64::from(page.height / page.width), 0.01);
        assert_eq!(
            (&picture.webp[..4], &picture.webp[8..12]),
            (&b"RIFF"[..], &b"WEBP"[..])
        );
    }
    assert!(preview("pages.tif", 2, None).is_ok());
    let error = preview("text.pdf", 7, None).unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::NoSuchPage { page: 8 })),
        "{error}"
    );
    let error = preview("page.png", 0, Some(100_000)).unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::PictureTooLarge { .. })),
        "{error}"
    );
}

/// A page with an extreme shape still has a picture.
/// A business card does not become as wide as a letter.
#[test]
fn a_small_page_is_drawn_with_at_most_300_dpi() {
    let file = folder("small").join("small.pdf");
    let content = crate::archive::pdf_of(&[
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 72 100.8]>>",
    ]);
    std::fs::write(&file, content).unwrap();
    let preview = Preview {
        page: 0,
        width: 500,
        height: 5000,
        pixels: None,
    };
    let picture = PROCESSING
        .picture(&file, Source::Pdf, preview, &Stop::default())
        .unwrap();
    assert_eq!(picture.width, 300);
    assert!(picture.height.abs_diff(420) <= 1, "{}", picture.height);
}

#[test]
fn a_very_flat_page_has_a_preview() {
    let preview = Preview {
        page: 0,
        width: 500,
        height: 5000,
        pixels: None,
    };
    let file = folder("flat").join("flat.pdf");
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 14000 1]>>";
    let content = crate::archive::pdf_of(&[
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        page,
    ]);
    std::fs::write(&file, content).unwrap();
    let picture = PROCESSING
        .picture(&file, Source::Pdf, preview, &Stop::default())
        .unwrap();
    assert!(
        picture.height >= 1,
        "{} x {}",
        picture.width,
        picture.height
    );
}
