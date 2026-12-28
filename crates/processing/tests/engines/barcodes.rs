//! Read the same independent labels that we use to compare the importers.

use depaper_processing::{BarcodeSettings, Source, Stop};
use depaper_test_documents::barcodes::samples;

use crate::common::{PROCESSING, folder};

#[test]
fn keep_all_labels_in_page_order() {
    let path = folder("all-codes");
    for stack in samples() {
        let file = path.join(stack.name);
        std::fs::write(&file, stack.content).unwrap();
        let source = if stack.name.ends_with(".tiff") {
            Source::Picture
        } else {
            Source::Pdf
        };
        let codes = PROCESSING
            .barcodes(&file, source, &BarcodeSettings::default(), &Stop::new())
            .unwrap();
        let expected = stack
            .pages
            .iter()
            .enumerate()
            .flat_map(|(i, page)| {
                page.codes
                    .iter()
                    .map(move |code| (i + 1, code.format, code.value))
            })
            .collect::<Vec<_>>();
        let read = codes
            .iter()
            .map(|code| {
                (
                    code.page as usize,
                    code.format.as_str(),
                    code.value.as_str(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(read, expected, "{}", stack.name);
    }
}

#[test]
fn a_missing_tiff_directory_is_not_an_empty_reading() {
    let path = folder("missing-labels").join("broken.tiff");
    let mut bytes = samples()
        .into_iter()
        .find(|s| s.name == "scanner.tiff")
        .unwrap()
        .content;
    // Keep the first frame intact but lose the pointer to the next directory.
    let first = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let entries = u16::from_le_bytes(bytes[first..first + 2].try_into().unwrap());
    let next = first + 2 + usize::from(entries) * 12;
    bytes[next..next + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    let mut settings = BarcodeSettings::default();
    let read = |s: &BarcodeSettings| PROCESSING.barcodes(&path, Source::Picture, s, &Stop::new());
    assert!(read(&settings).is_err());
    settings.max_pages = 1;
    assert!(read(&settings).unwrap().is_empty());
}

#[test]
fn a_wrong_pdf_page_count_is_not_an_empty_reading() {
    let path = folder("hidden-labels").join("short.pdf");
    let mut objects = crate::damage::pages(&[Some("Receipt"), Some("Parcel")]);
    objects[1] = objects[1].replace("/Count 2", "/Count 1");
    std::fs::write(&path, crate::archive::pdf_of(&objects)).unwrap();
    let result = PROCESSING.barcodes(
        &path,
        Source::Pdf,
        &BarcodeSettings::default(),
        &Stop::new(),
    );
    assert!(result.is_err());
}

#[test]
fn a_page_limit_does_not_change_the_input() {
    let sample = samples()
        .into_iter()
        .find(|stack| stack.name == "stack.pdf")
        .unwrap();
    let file = folder("limit-codes").join(sample.name);
    std::fs::write(&file, &sample.content).unwrap();
    let mut settings = BarcodeSettings {
        max_pages: 1,
        dpi: 150,
        upscale: 2.0,
        ..Default::default()
    };
    let read = |settings: &BarcodeSettings| {
        PROCESSING.barcodes(&file, Source::Pdf, settings, &Stop::new())
    };
    assert!(read(&settings).unwrap().is_empty());
    settings.max_pages = 2;
    let codes = read(&settings).unwrap();
    assert_eq!(codes.len(), 1);
    assert_eq!((codes[0].page, codes[0].value.as_str()), (2, "PATCHT"));
    settings.upscale = f64::MAX;
    assert!(read(&settings).is_err());
    let stop = Stop::new();
    stop.stop();
    assert!(
        PROCESSING
            .barcodes(&file, Source::Pdf, &BarcodeSettings::default(), &stop)
            .is_err()
    );
    assert_eq!(std::fs::read(&file).unwrap(), sample.content);
}
