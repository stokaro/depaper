//! Scans that are dirty, tilted or turned. `clean` changes only what the
//! recognition reads, and the settings can forbid each change of the page.

use depaper_processing::{Clean, Mode, Processed};
use depaper_test_documents::Word;

use crate::archive::pdf_of;
use crate::common::*;

/// The share of dark points in a part of a page, from 0 to 1. The part is
/// left, top, right and bottom in points.
fn darkness(page: &Drawn, dpi: u32, part: [f32; 4]) -> f64 {
    let scale = dpi as f32 / 72.0;
    let [left, top, right, bottom] = part.map(|value| (value * scale) as usize);
    let rows = (top..bottom.min(page.height)).map(|y| y * page.width);
    let points = rows.flat_map(|row| &page.pixels[row + left..row + right.min(page.width)]);
    let (mut dark, mut all) = (0, 0);
    for point in points {
        dark += u32::from(*point < 100);
        all += 1;
    }
    f64::from(dark) / f64::from(all)
}

fn archive_pages(processed: &Processed, dpi: u32) -> Vec<Drawn> {
    draw(processed.archive.as_ref().unwrap(), dpi, true)
}

/// The rows without ink between the lines in the middle of a letter. Lines that
/// are not level leave few.
fn free_rows(processed: &Processed) -> usize {
    let page = &archive_pages(processed, 100)[0];
    let is_free = |row: &&[u8]| row.iter().all(|point| *point > 150);
    let rows = page.pixels.chunks(page.width);
    rows.skip(220).take(200).filter(is_free).count()
}

/// The share of the words that stand close to their place on a page that is
/// tilted by some degrees.
fn at_tilted_places(found: &[Word], wanted: &depaper_test_documents::Page, degrees: f32) -> f64 {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let (width, height) = (wanted.width, wanted.height);
    let middle = |word: &Word| {
        (
            (word.left + word.right) / 2.0,
            (word.top + word.bottom) / 2.0,
        )
    };
    let is_there = |word: &&Word| {
        let (x, y) = middle(word);
        let (x, y) = (x - width / 2.0, y - height / 2.0);
        let (x, y) = (
            x * cosine - y * sine + width / 2.0,
            x * sine + y * cosine + height / 2.0,
        );
        found.iter().any(|other| {
            let (left, top) = middle(other);
            other.text == word.text && (left - x).abs() < 4.0 && (top - y).abs() < 4.0
        })
    };
    wanted.words.iter().filter(is_there).count() as f64 / wanted.words.len() as f64
}

#[test]
fn a_tilted_page_is_level_in_the_archive_file() {
    let name = "scan-tilted.pdf";
    let level = process(name, |_| {});
    let tilt = level.report.pages[0].leveled;
    assert!(
        tilt.is_some_and(|tilt| (tilt - 3.0).abs() < 0.2),
        "{tilt:?}"
    );
    assert!(free_rows(&level) > 80, "{}", free_rows(&level));
    assert_eq!(found(words(&sample(name).facts), &level.text), 1.0);
}

/// A text without its signs. With 100 dpi, a period can look like a comma, also
/// on a page that is level.
fn without_signs(text: &str) -> String {
    let is_kept = |sign: &char| sign.is_alphanumeric() || sign.is_whitespace();
    text.chars().filter(is_kept).collect()
}

/// The recognition reads a level copy also when the page has to stay.
#[test]
fn a_tilted_page_that_stays_loses_no_words() {
    let stays = [
        (Mode::Auto, false),
        (Mode::Force, false),
        // The other text of the page would not be level after that.
        (Mode::Redo, true),
    ];
    for (name, tilts) in [
        ("scan-tilted.pdf", &[3.0][..]),
        ("scan-tilted-pages.pdf", &[3.0, 6.0, 6.0]),
    ] {
        let facts = &sample(name).facts;
        let wanted = without_signs(&words(facts).join(" "));
        for (mode, deskew) in stays {
            let processed = process(name, |settings| {
                (settings.mode, settings.deskew) = (mode, deskew);
            });
            assert!(
                free_rows(&processed) < 40,
                "{name}: {}",
                free_rows(&processed)
            );
            let text = without_signs(&processed.text);
            assert_eq!(found(wanted.split(' '), &text), 1.0, "{name}");
            let seen = see(processed.archive.as_ref().unwrap());
            assert_eq!(seen.pages.len(), tilts.len());
            for (index, tilt) in tilts.iter().enumerate() {
                let page = &processed.report.pages[index];
                assert_eq!(page.leveled, None, "{name}");
                // Only this mode draws each page again.
                assert_eq!(page.picture.is_some(), mode == Mode::Force, "{name}");
                let words = &seen.pages[index].words;
                let share = at_tilted_places(words, &facts.pages[index], *tilt);
                assert!(share > 0.95, "{name}, page {}: {share}", index + 1);
            }
        }
    }
    // Tesseract finds no word on such a page before it is level, so its
    // direction is known only after that.
    let name = "scan-turned-tilted.pdf";
    let facts = &sample(name).facts;
    let wanted = without_signs(&words(facts).join(" "));
    let turned = process(name, |settings| settings.mode = Mode::Redo);
    let text = without_signs(&turned.text);
    assert_eq!(found(wanted.split(' '), &text), 1.0, "{text}");
    let seen = see(turned.archive.as_ref().unwrap());
    for (index, turn) in [270, 180, 90].into_iter().enumerate() {
        assert_eq!(turned.report.pages[index].turned, turn);
        let words = &seen.pages[index].words;
        let share = at_tilted_places(words, &facts.pages[index], 6.0);
        assert!(share > 0.95, "{name}, page {}: {share}", index + 1);
    }
    // Here only a few lines prove the tilt.
    let slip = process("scan-tilted-slip.pdf", |settings| {
        settings.mode = Mode::Redo
    });
    assert!(slip.text.contains("the two lamps"), "{}", slip.text);
    assert_eq!(slip.report.pages[0].picture, None);
}

#[test]
fn slanted_lines_and_an_empty_sheet_stay() {
    for name in ["odd-slanted-lines.pdf", "scan-empty.pdf"] {
        for mode in [Mode::Auto, Mode::Redo] {
            let processed = process(name, |settings| settings.mode = mode);
            let page = &processed.report.pages[0];
            assert_eq!(
                (&*processed.text, page.leveled, page.turned, &page.picture),
                ("", None, 0, &None),
                "{name}"
            );
        }
    }
}

#[test]
fn a_turned_scan_is_turned_back_unless_the_settings_forbid_it() {
    let turns = |processed: &Processed| -> Vec<_> {
        let pages = processed.report.pages.iter();
        pages.map(|page| page.turned).collect()
    };
    let name = "scan-turned.pdf";
    let facts = &sample(name).facts;
    let processed = process(name, |_| {});
    assert_eq!(turns(&processed), [0, 270, 180, 90]);
    assert!(found(words(facts), &processed.text) > 0.97);
    // The head of the letter is at the top of each page, and nothing at the
    // bottom.
    for page in archive_pages(&processed, 150) {
        assert!(page.height > page.width);
        assert!(darkness(&page, 150, [60.0, 60.0, 535.0, 360.0]) > 0.02);
        assert_eq!(darkness(&page, 150, [60.0, 480.0, 535.0, 780.0]), 0.0);
    }
    let processed = process(name, |settings| settings.rotate = false);
    assert_eq!(turns(&processed), [0; 4]);
    let page = &archive_pages(&processed, 150)[2];
    assert_eq!(darkness(page, 150, [60.0, 60.0, 535.0, 360.0]), 0.0);
}

/// Tesseract is never very sure about the direction of a page with few words.
#[test]
fn a_page_with_few_lines_is_turned_only_with_a_low_threshold() {
    let name = "scan-short-turned.pdf";
    let processed = process(name, |_| {});
    assert_eq!(processed.report.pages[0].turned, 0);
    let processed = process(name, |settings| settings.rotate_threshold = 2.0);
    assert_eq!(processed.report.pages[0].turned, 180);
    assert_eq!(found(words(&sample(name).facts), &processed.text), 1.0);
}

#[test]
fn dots_go_only_from_the_page_that_is_cleaned_at_the_end() {
    let dots = |processed: &Processed| {
        // Below the text there are only dots.
        darkness(
            &archive_pages(processed, 300)[0],
            300,
            [0.0, 450.0, 595.0, 841.0],
        )
    };
    let name = "scan-noisy.pdf";
    let original = draw(&sample(name).file, 300, true);
    let original = darkness(&original[0], 300, [0.0, 450.0, 595.0, 841.0]);
    let clean = |clean| process(name, |settings| settings.clean = clean);
    let input = clean(Clean::Input);
    assert_eq!(dots(&input), original);
    let last = clean(Clean::Final);
    assert!(
        dots(&last) * 10.0 < original,
        "{} of {original}",
        dots(&last)
    );
    assert!(!input.report.pages[0].is_cleaned && last.report.pages[0].is_cleaned);
    let (options, warnings) =
        depaper_processing::UserArguments::read(r#"{"unpaper_args": "--no-noisefilter"}"#);
    assert!(warnings.is_empty());
    let keep = process(name, |settings| {
        settings.clean = Clean::Final;
        *settings = options.apply(settings);
    });
    // Removing the borders still redraws the page. Compare the ink with
    // that same redraw and only the dot filter switched off.
    let borders_only = process(name, |settings| {
        settings.clean = Clean::Final;
        settings.remove_dots = false;
    });
    assert_eq!(dots(&keep), dots(&borders_only));
    assert!(dots(&keep) > original * 0.75);
    // `redo` never changes the page.
    let redo = process(name, |settings| {
        (settings.clean, settings.mode) = (Clean::Final, Mode::Redo);
    });
    assert_eq!(dots(&redo), original);
    // The disabled filter leaves the noise in the input to OCR too.
    assert_eq!(keep.text, borders_only.text);
    for processed in [input, last, redo] {
        let share = found(words(&sample(name).facts), &processed.text);
        assert!(share > 0.9, "{share}");
    }
}

#[test]
fn the_lid_goes_and_a_shadow_and_a_dark_bar_with_words_stay() {
    const LID: [f32; 4] = [555.0, 10.0, 590.0, 835.0];
    const SHADOW: [f32; 4] = [2.0, 100.0, 7.0, 600.0];
    const BAR: [f32; 4] = [2.0, 2.0, 590.0, 40.0];
    let name = "scan-borders.pdf";
    let facts = &sample(name).facts;
    for (clean, wanted) in [
        (Clean::None, [1.0, 1.0, 1.0]),
        (Clean::Input, [1.0, 1.0, 1.0]),
        // The shadow is not nearly black, so a person still sees it.
        (Clean::Final, [0.0, 1.0, 1.0]),
    ] {
        let processed = process(name, |settings| settings.clean = clean);
        assert_eq!(found(words(facts), &processed.text), 1.0, "{clean:?}");
        let pages = archive_pages(&processed, 50);
        let areas = [LID, SHADOW, BAR];
        for ((page, area), wanted) in pages.iter().zip(areas).zip(wanted) {
            assert_near(darkness(page, 50, area), wanted, 0.01);
        }
    }
}

/// The words can be close to the inner side of the bar.
#[test]
fn a_thin_dark_bar_stays_with_its_words() {
    let name = "scan-dark-bars.pdf";
    let facts = &sample(name).facts;
    let original = draw(&sample(name).file, 50, true);
    for clean in [Clean::None, Clean::Input, Clean::Final] {
        let processed = process(name, |settings| settings.clean = clean);
        assert_eq!(
            found(words(facts), &processed.text),
            1.0,
            "{clean:?}: {}",
            processed.text
        );
        let pages = archive_pages(&processed, 50);
        for (page, original) in pages.iter().zip(&original) {
            for area in [[0.0, 0.0, 298.0, 25.0], [0.0, 395.0, 298.0, 420.0]] {
                let wanted = darkness(original, 50, area);
                assert!(wanted > 0.2, "{wanted}");
                assert_near(darkness(page, 50, area), wanted, 0.01);
            }
        }
    }
}

/// A TIFF file with colors and without compression.
fn color_scan(
    dpi: u32,
    (width, height): (usize, usize),
    rows: &dyn Fn(usize) -> Vec<u8>,
) -> Vec<u8> {
    const ROWS: usize = 100;
    const HEAD: usize = 8;
    let strip = width * 3 * ROWS;
    let count = height / ROWS;
    let mut file = b"II*\0".to_vec();
    file.extend((HEAD as u32 + (strip * count) as u32).to_le_bytes());
    for strip in 0..count {
        file.extend(rows(strip * ROWS).repeat(ROWS));
    }
    let table = file.len() + 2 + 12 * 12 + 4;
    let entries: [(u16, u16, usize, usize); 12] = [
        (256, 4, 1, width),
        (257, 4, 1, height),
        (258, 3, 3, table),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, count, table + 14),
        (277, 3, 1, 3),
        (278, 4, 1, ROWS),
        (279, 4, count, table + 14 + 4 * count),
        (282, 5, 1, table + 6),
        (283, 5, 1, table + 6),
        (296, 3, 1, 2),
    ];
    file.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        file.extend(tag.to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend((count as u32).to_le_bytes());
        file.extend((value as u32).to_le_bytes());
    }
    file.extend([0; 4]);
    file.extend([8_u16; 3].map(u16::to_le_bytes).concat());
    file.extend([dpi, 1].map(u32::to_le_bytes).concat());
    let starts = (0..count).map(|index| (HEAD + index * strip) as u32);
    file.extend(starts.flat_map(u32::to_le_bytes));
    file.extend([(strip as u32).to_le_bytes()].repeat(count).concat());
    file
}

/// A small receipt on the glass of a large scanner.
#[test]
fn a_large_scan_with_much_lid_fits_into_the_memory() {
    const DPI: usize = 600;
    let pixels = |millimeters: usize| millimeters * DPI * 10 / 254;
    // About the size A3.
    let size = (7000, 9900);
    let row = |row: usize| {
        let is_paper = (pixels(50)..pixels(170)).contains(&row);
        let is_line = is_paper && (row / 100).is_multiple_of(3);
        let mut colors = [30, 26, 22].repeat(size.0);
        if is_paper {
            colors[3 * pixels(40)..3 * pixels(120)].fill(245);
        }
        if is_line {
            for word in 0..8 {
                let left = pixels(45 + 9 * word);
                colors[3 * left..3 * (left + pixels(7))].fill(20);
            }
        }
        colors
    };
    let file = folder("large-scan").join("receipt.tif");
    std::fs::write(&file, color_scan(DPI as u32, size, &row)).unwrap();
    let settings = settings(|settings| settings.clean = Clean::Final);
    let stop = depaper_processing::Stop::default();
    let processed = PROCESSING.process(&file, source("receipt.tif"), &settings, &stop);
    // It has more than 200 MB.
    std::fs::remove_file(&file).unwrap();
    let page = &archive_pages(&processed.unwrap(), 50)[0];
    // The lid is gone, and the lines on the paper are there.
    assert_near(darkness(page, 50, [0.0, 500.0, 842.0, 1180.0]), 0.0, 0.001);
    let ink = darkness(page, 50, [114.0, 142.0, 340.0, 480.0]);
    assert!((0.1..0.6).contains(&ink), "{ink}");
}

#[test]
fn an_option_for_unpaper_keeps_the_borders() {
    let (arguments, refusals) =
        depaper_processing::UserArguments::read(r#"{"unpaper_args": "--no-blackfilter"}"#);
    assert!(refusals.is_empty());
    let sample = sample("scan-borders.pdf");
    let settings = arguments.apply(&settings(|settings| settings.clean = Clean::Final));
    let stop = depaper_processing::Stop::default();
    let processed = PROCESSING
        .process(&sample.file, source("scan-borders.pdf"), &settings, &stop)
        .unwrap();
    let page = &archive_pages(&processed, 50)[0];
    assert!(darkness(page, 50, [555.0, 10.0, 590.0, 835.0]) > 0.99);
}

/// A form without its values, or the back of a sheet, has nothing to read and
/// nothing to clean.
#[test]
fn a_page_without_anything_on_it_is_no_mistake() {
    let folder = folder("blank");
    let file = folder.join("blank.pdf");
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 200]>>",
        "<</Type/Page/Parent 2 0 R>>",
    ];
    std::fs::write(&file, pdf_of(&objects.map(|it| it.as_bytes().to_vec()))).unwrap();
    for mode in [Mode::Auto, Mode::Force] {
        for clean in [Clean::None, Clean::Input, Clean::Final] {
            let settings = settings(|settings| {
                always(settings);
                (settings.mode, settings.clean) = (mode, clean);
            });
            let stop = depaper_processing::Stop::default();
            let processed = PROCESSING
                .process(&file, source("blank.pdf"), &settings, &stop)
                .unwrap();
            assert_eq!(processed.text.trim(), "");
            assert!(processed.archive.is_some());
        }
    }
}
