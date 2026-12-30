//! Larger PDF fixtures for tests of page order and scan resolution.
//! Generate them on demand so the ordinary engine suite stays small.

use super::{
    A4, Compression, Document, Eng, File, PDF, PageKind, Picture, Sheet, Style, Typeface, page,
};

/// A room label on every page makes gaps, duplicates and reordered pages visible.
pub fn register() -> Document {
    let mut file = File::new("Inspection register");
    let mut pages = Vec::new();
    for number in 1..=300 {
        let mut sheet = Sheet::blank(A4);
        sheet.add(Typeface::Sans, 18.0, 60.0, 80.0, "Inspection register");
        sheet.add(
            Typeface::Sans,
            14.0,
            60.0,
            120.0,
            &format!("Room-{number:03}"),
        );
        sheet.add(
            Typeface::Serif,
            12.0,
            60.0,
            160.0,
            "Both lamps work and the windows close.",
        );
        file.text_page(&sheet, Style::Embedded);
        pages.push(page(&sheet, PageKind::Text, Some(Eng)));
    }
    Document {
        name: "register.pdf",
        about: "A register with a different room label on each of 300 pages.",
        media_type: PDF,
        pages,
        content: file.finish(),
    }
}

/// A five by three inch page gives whole pixel dimensions at each resolution.
pub fn slips() -> Document {
    let mut sheet = Sheet::blank((360.0, 216.0));
    sheet.add(Typeface::Sans, 18.0, 28.0, 48.0, "Greenhouse service note");
    sheet.add(Typeface::Sans, 14.0, 28.0, 88.0, "Order number 48213");
    sheet.add(
        Typeface::Serif,
        12.0,
        28.0,
        130.0,
        "Check both water valves.",
    );
    sheet.add(Typeface::Serif, 12.0, 28.0, 154.0, "Return the blue key.");
    let mut file = File::new("Greenhouse service");
    let mut pages = Vec::new();
    for dpi in [100, 200, 300, 600] {
        let scan = Picture::of(&sheet, dpi).scanned();
        file.scanned_page(&scan, Compression::Jpeg);
        pages.push(page(&sheet, PageKind::Picture, Some(Eng)));
    }
    Document {
        name: "slips.pdf",
        about: "One service note scanned at 100, 200, 300 and 600 dpi, in that order.",
        media_type: PDF,
        pages,
        content: file.finish(),
    }
}

/// A word that is easy to search for and a different room number on
/// every scan let the client check the result after timing the upload.
pub fn import_pdfs() -> [Document; 2] {
    let mut letter = File::new("Delivery note");
    let mut sheet = Sheet::blank(A4);
    sheet.add(Typeface::Sans, 20.0, 60.0, 80.0, "Orchard delivery");
    sheet.add(
        Typeface::Sans,
        14.0,
        60.0,
        130.0,
        "Two crates of apples arrived this morning.",
    );
    sheet.add(
        Typeface::Sans,
        14.0,
        60.0,
        160.0,
        "Please return both crates after lunch.",
    );
    letter.text_page(&sheet, Style::Embedded);
    let mut scans = File::new("Maintenance log");
    let mut pages = Vec::new();
    for room in 48230..48240 {
        let mut sheet = Sheet::blank(A4);
        sheet.add(Typeface::Sans, 20.0, 60.0, 80.0, "Greenhouse inspection");
        sheet.add(Typeface::Sans, 18.0, 60.0, 130.0, &format!("Room {room}"));
        sheet.add(
            Typeface::Sans,
            14.0,
            60.0,
            180.0,
            "The windows open and both water valves work.",
        );
        let picture = Picture::of(&sheet, 200).black_and_white();
        scans.scanned_page(&picture, Compression::Fax);
        pages.push(page(&sheet, PageKind::Picture, Some(Eng)));
    }
    [
        Document {
            name: "delivery.pdf",
            about: "One page of text with an embedded font.",
            media_type: PDF,
            pages: vec![page(&sheet, PageKind::Text, Some(Eng))],
            content: letter.finish(),
        },
        Document {
            name: "inspection.pdf",
            about: "Ten scanned pages with one room per page.",
            media_type: PDF,
            pages,
            content: scans.finish(),
        },
    ]
}
