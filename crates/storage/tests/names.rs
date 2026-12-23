//! Names of new files, as in the contract of issue 51.

use depaper_storage::{bundle_name, default_name, extension, thumbnail_name};

#[test]
fn a_document_without_a_name_has_its_number_with_seven_digits() {
    assert_eq!(default_name(12, ".pdf"), "0000012.pdf");
    assert_eq!(default_name(12, ""), "0000012");
    assert_eq!(default_name(12_345_678, ".txt"), "12345678.txt");
}

#[test]
fn a_thumbnail_and_a_bundle_have_fixed_names() {
    assert_eq!(thumbnail_name(123), "0000123.webp");
    assert_eq!(bundle_name("Xq3"), "Xq3.zip");
}

#[test]
fn the_extension_follows_the_detected_type() {
    let table = [
        ("application/pdf", ".pdf"),
        ("image/jpeg", ".jpg"),
        ("image/png", ".png"),
        ("image/gif", ".gif"),
        ("image/bmp", ".bmp"),
        ("image/webp", ".webp"),
        ("image/heic", ".heic"),
        ("image/tiff", ".tif"),
        ("text/plain", ".txt"),
        ("text/csv", ".csv"),
        ("application/csv", ".csv"),
        ("message/rfc822", ".eml"),
        ("application/msword", ".doc"),
        (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ".docx",
        ),
        ("application/vnd.ms-excel", ".xls"),
        (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ".xlsx",
        ),
        ("application/vnd.ms-powerpoint", ".ppt"),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ".pptx",
        ),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            ".ppsx",
        ),
        ("application/vnd.oasis.opendocument.text", ".odt"),
        ("application/vnd.oasis.opendocument.spreadsheet", ".ods"),
        ("application/vnd.oasis.opendocument.presentation", ".odp"),
        ("application/vnd.oasis.opendocument.graphics", ".odg"),
        ("text/rtf", ".rtf"),
    ];
    for (mime_type, expected) in table {
        assert_eq!(extension(mime_type, false), expected, "{mime_type}");
    }
}

#[test]
fn remote_ocr_changes_only_the_extension_of_tiff() {
    assert_eq!(extension("image/tiff", true), ".tiff");
    assert_eq!(extension("image/jpeg", true), ".jpg");
}

#[test]
fn another_type_has_its_usual_extension_or_none() {
    assert_eq!(extension("text/html", false), ".html");
    assert_eq!(extension("image/svg+xml", false), ".svg");
    assert_eq!(extension("application/x-unknown-to-everyone", false), "");
    assert_eq!(extension("", false), "");
}
