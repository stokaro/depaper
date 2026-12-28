//! A form has its own size. Always use the same test file as the importer.

use depaper_processing::{Languages, Source, Stop, ZoneArea, ZoneReader};

use crate::common::{PROCESSING, found, sample, texts, words};

fn area(x: u32, y: u32, width: u32, height: u32) -> ZoneArea {
    ZoneArea {
        x,
        y,
        width,
        height,
        source_width: None,
        source_height: None,
    }
}

fn english() -> ZoneReader {
    ZoneReader::Text(Languages::default())
}

#[test]
fn the_same_title_at_two_scales_and_no_guess_for_bad_areas() {
    let stop = Stop::new();
    let file = &sample("producer-cairo.pdf").file;
    let page = PROCESSING
        .zone_page(file, Source::Pdf, 1, None, &stop)
        .unwrap();
    let original = area(0, 165, 2300, 248);
    let half = ZoneArea {
        source_width: Some(1240),
        source_height: Some(1754),
        ..area(0, 83, 1150, 124)
    };
    for part in [original, half, area(0, 165, u32::MAX, 248)] {
        let text = page.read(part, english(), &stop).unwrap().unwrap();
        assert_eq!(text, "Marlowe Street Boiler Service");
    }
    for part in [area(u32::MAX, 0, 3, 10), area(0, 0, 50, 1)] {
        assert_eq!(page.read(part, english(), &stop).unwrap(), None);
    }
    let missing = ZoneReader::Text(Languages::parse("qqq").unwrap());
    assert!(page.read(original, missing, &stop).is_err());
    assert!(page.read(original, english(), &stop).unwrap().is_some());
    assert!(
        PROCESSING
            .zone_page(file, Source::Pdf, 9, None, &stop)
            .is_err()
    );
}

#[test]
fn read_the_barcode_instead_of_the_letters() {
    let file = crate::common::folder("barcode").join("label.png");
    std::fs::write(&file, depaper_test_documents::barcode_label()).unwrap();
    let stop = Stop::new();
    let page = PROCESSING
        .zone_page(&file, Source::Picture, 1, None, &stop)
        .unwrap();
    let whole = area(0, 0, u32::MAX, u32::MAX);
    let text = page.read(whole, ZoneReader::Barcode, &stop).unwrap();
    assert_eq!(text.as_deref(), Some("Marlowe 40713"));
    let corner = area(0, 0, 20, 20);
    let empty = page.read(corner, ZoneReader::Barcode, &stop).unwrap();
    assert_eq!(empty.as_deref(), Some(""));
}

#[test]
fn the_form_editor_gets_a_color_jpeg_at_half_the_reading_resolution() {
    let file = &sample("producer-cairo.pdf").file;
    let stop = Stop::new();
    use std::io::Read;
    let mut jpeg = PROCESSING.form_page(file, 1, &stop).unwrap();
    let mut data = Vec::new();
    jpeg.read_to_end(&mut data).unwrap();
    assert!(data.starts_with(&[0xff, 0xd8]));
    let image = image::load_from_memory(&data).unwrap();
    assert!((1239..=1241).contains(&image.width()), "{}", image.width());
    assert!(
        (1753..=1755).contains(&image.height()),
        "{}",
        image.height()
    );
    assert!(PROCESSING.form_page(file, 0, &stop).is_err());
    let last = i32::try_from(sample("producer-cairo.pdf").facts.pages.len()).unwrap();
    assert!(PROCESSING.form_page(file, last, &stop).is_ok());
    assert!(PROCESSING.form_page(file, last + 1, &stop).is_err());
}

#[test]
fn a_last_frame_and_a_photo_are_upright() {
    let stop = Stop::new();
    let whole = area(0, 0, u32::MAX, u32::MAX);
    let file = sample("pages.tif");
    let last = PROCESSING
        .zone_page(&file.file, Source::Picture, -1, None, &stop)
        .unwrap();
    let french = ZoneReader::Text(Languages::parse("fra").unwrap());
    let text = last.read(whole, french, &stop).unwrap().unwrap();
    assert!(
        found(texts(&file.facts.pages[2].words), &text) > 0.9,
        "{text}"
    );
    assert!(
        PROCESSING
            .zone_page(&file.file, Source::Picture, 9, None, &stop)
            .is_err()
    );

    let photo = sample("photo-turned.jpg");
    let page = PROCESSING
        .zone_page(&photo.file, Source::Picture, 1, None, &stop)
        .unwrap();
    let text = page.read(whole, english(), &stop).unwrap().unwrap();
    assert!(found(words(&photo.facts), &text) > 0.9, "{text}");
}
