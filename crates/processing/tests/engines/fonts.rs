//! Fonts that a PDF names and does not contain. No letter may vanish without a
//! word, neither from the page nor from the text.

use depaper_processing::{ArchiveFiles, Mode, Output, PagePicture, Preview, Source, Stop};

use crate::common::*;

fn picture(name: &'static str, page: usize) -> PagePicture {
    let preview = Preview {
        page,
        width: 2400,
        height: 3400,
        pixels: None,
    };
    let file = &sample(name).file;
    let drawn = PROCESSING.picture(file, Source::Pdf, preview, &Stop::default());
    drawn.unwrap()
}

fn gray(picture: &PagePicture) -> image::GrayImage {
    let read = image::load_from_memory(&picture.webp).unwrap();
    read.into_luma8()
}

/// The dark points in the box of each word.
fn ink(picture: &image::GrayImage, facts: &depaper_test_documents::Page) -> Vec<usize> {
    let scale = picture.width() as f32 / facts.width;
    let count = |word: &depaper_test_documents::Word| {
        let across = (word.left * scale) as u32..(word.right * scale) as u32;
        let down = (word.top * scale) as u32..(word.bottom * scale) as u32;
        let points = down.flat_map(|y| across.clone().map(move |x| (x, y)));
        let is_dark = |(x, y): &(u32, u32)| picture.get_pixel(*x, *y).0[0] < 128;
        points.filter(is_dark).count()
    };
    facts.words.iter().map(count).collect()
}

/// The last page of these files has the fonts, and the other ones only name
/// them.
#[test]
fn letters_outside_of_western_europe_look_as_with_the_font() {
    for name in ["named-cyrillic.pdf", "named-polish.pdf", "named-greek.pdf"] {
        let pages = &sample(name).facts.pages;
        let last = pages.len() - 1;
        let right = gray(&picture(name, last));
        let wanted = ink(&right, &pages[last]);
        for (page, facts) in pages[..last].iter().enumerate() {
            let drawn = gray(&picture(name, page));
            assert_eq!(drawn.dimensions(), right.dimensions());
            let there = ink(&drawn, facts);
            for ((there, wanted), word) in there.iter().zip(&wanted).zip(&facts.words) {
                let difference = there.abs_diff(*wanted);
                assert!(
                    difference * 5 <= *wanted + 25,
                    "{name}: {word:?} {there} {wanted}"
                );
            }
        }
    }
}

#[test]
fn such_a_page_gets_an_archive_file_with_all_words() {
    for name in ["named-cyrillic.pdf", "named-polish.pdf", "named-greek.pdf"] {
        let processed = process(name, always);
        let archive = assert_archive(&processed, Output::PdfA2);
        let facts = &sample(name).facts;
        assert_near(found(words(facts), &see(&archive).text), 1.0, 0.0);
        assert_near(found(words(facts), &processed.text), 1.0, 0.0);
        let pages = &processed.report.pages;
        let is_picture = |page: &depaper_processing::PageReport| page.picture.is_some();
        assert!(is_picture(&pages[0]) && !is_picture(pages.last().unwrap()));
    }
}

#[test]
fn japanese_letters_can_be_read_from_the_picture() {
    let processed = process("named-japanese.pdf", |settings| {
        settings.mode = Mode::Force;
        always(settings);
    });
    assert_archive(&processed, Output::PdfA2);
    let facts = &sample("named-japanese.pdf").facts;
    let read: String = processed.text.split_whitespace().collect();
    let wanted: String = words(facts).concat();
    let there = wanted.chars().filter(|letter| read.contains(*letter));
    let part = there.count() as f64 / wanted.chars().count() as f64;
    assert!(part > 0.95, "{part}: {read}");
}

/// The recognition does not know Czech here, and reads "castka".
#[test]
fn a_short_text_is_not_replaced_by_a_worse_reading() {
    let name = "named-czech-short.pdf";
    let wanted = words(&sample(name).facts).join(" ");
    for mode in [Mode::Auto, Mode::Redo] {
        let processed = process(name, |settings| settings.mode = mode);
        assert_eq!(processed.text, wanted, "{mode:?}");
        let archive = assert_archive(&processed, Output::PdfA2);
        assert_eq!(see(&archive).text.trim(), wanted);
    }
}

/// No free font of Depaper has Georgian letters. The scan below them is read.
#[test]
fn a_page_with_missing_letters_gets_no_archive_file() {
    let name = "named-georgian.pdf";
    let facts = &sample(name).facts;
    for mode in [Mode::Auto, Mode::Off, Mode::Redo, Mode::Force] {
        for output in [Output::PdfA2, Output::Pdf] {
            let processed = process(name, |settings| {
                settings.mode = mode;
                settings.archive_files = ArchiveFiles::Always;
                settings.output = output;
            });
            let case = format!("{mode:?} {output:?}: {}", processed.report);
            let least = if mode == Mode::Off { 0.08 } else { 1.0 };
            assert!(found(words(facts), &processed.text) >= least, "{case}");
            assert!(processed.text.starts_with("მიღებულია"), "{case}");
            // A normal PDF can keep the page with the name of the font.
            if output == Output::Pdf {
                assert!(processed.archive.is_some(), "{case}");
                continue;
            }
            assert!(processed.archive.is_none(), "{case}");
            assert!(case.contains("page 1: 18 letters are missing"), "{case}");
            assert!(case.contains("Sylfaen"), "{case}");
        }
    }
}

#[test]
fn without_the_free_fonts_no_letter_vanishes_in_silence() {
    let poor = processing(|programs, _| programs.fonts.clear());
    let read = |name, change: fn(&mut depaper_processing::Settings)| {
        let file = &sample(name).file;
        let processed = poor.process(file, Source::Pdf, &settings(change), &Stop::default());
        processed.unwrap()
    };
    for name in [
        "named-cyrillic.pdf",
        "named-polish.pdf",
        "named-greek.pdf",
        "named-japanese.pdf",
    ] {
        let processed = read(name, always);
        assert!(processed.archive.is_none(), "{name}");
        let report = processed.report.to_string();
        assert!(
            report.contains("there is no archive file"),
            "{name}: {report}"
        );
        let facts = &sample(name).facts;
        assert_near(found(words(facts), &processed.text), 1.0, 0.0);
    }
    let short = read("named-czech-short.pdf", |_| {});
    assert_eq!(short.text, "Příloha č. 7, částka za běžné zboží");
    assert!(short.archive.is_none());
    // The own fonts of PDFium are enough for English.
    assert!(read("text-base-fonts.pdf", always).archive.is_some());
}

/// Two fonts with own codes for their letters, whose files are not there. The
/// table for the text is there, so the text is right, but nobody knows how the
/// letters look.
#[test]
fn codes_without_their_font_make_no_archive_file() {
    let sentence = "The letters of this page have own numbers which only the missing font knows";
    let mut letters: Vec<char> = sentence.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let code = |letter: char| letters.iter().position(|other| *other == letter).unwrap() + 33;
    for is_long in [true, false] {
        let digits = if is_long { 4 } else { 2 };
        let hex = |letter: char| format!("{:0digits$X}", code(letter));
        let shown: String = sentence.chars().map(hex).collect();
        let pairs: String = letters
            .iter()
            .map(|letter| format!("<{}><{:04X}>\n", hex(*letter), u32::from(*letter)))
            .collect();
        let table = format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /A def \
             /CMapType 2 def 1 begincodespacerange <{}><{}> endcodespacerange {} beginbfchar\n\
             {pairs}endbfchar endcmap end end",
            "0".repeat(digits),
            "F".repeat(digits),
            letters.len(),
        );
        let (first, last) = (33, 32 + letters.len());
        let font = if is_long {
            "<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Lost/Encoding/Identity-H\
             /DescendantFonts[6 0 R]/ToUnicode 7 0 R>>"
                .to_owned()
        } else {
            let names: String = (first..=last).map(|code| format!("/g{code}")).collect();
            format!(
                "<</Type/Font/Subtype/Type1/BaseFont/ABCDEF+Lost/FirstChar {first}/LastChar {last}\
                 /Widths[{}]/Encoding<</Differences[{first}{names}]>>/FontDescriptor 8 0 R\
                 /ToUnicode 7 0 R>>",
                "500 ".repeat(letters.len()),
            )
        };
        let stream = |entries: &str, content: &str| {
            let length = content.len();
            format!("<<{entries}/Length {length}>>stream\n{content}\nendstream")
        };
        let file = folder("lost-font").join(format!("{is_long}.pdf"));
        let content = crate::archive::pdf_of(&[
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>".to_owned(),
            stream("", &format!("BT /F 11 Tf 50 700 Td <{shown}> Tj ET")),
            font,
            "<</Type/Font/Subtype/CIDFontType2/BaseFont/ABCDEF+Lost/CIDSystemInfo<<\
             /Registry(Adobe)/Ordering(Identity)/Supplement 0>>/DW 500/FontDescriptor 8 0 R\
             /CIDToGIDMap 9 0 R>>"
                .to_owned(),
            stream("", &table),
            "<</Type/FontDescriptor/FontName/ABCDEF+Lost/Flags 4/FontBBox[0 -200 1000 900]\
             /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80>>"
                .to_owned(),
            stream("", &"\0A".repeat(200)),
        ]);
        std::fs::write(&file, content).unwrap();
        for change in [
            always as fn(&mut depaper_processing::Settings),
            |settings| {
                always(settings);
                settings.mode = Mode::Force;
            },
        ] {
            let settings = settings(change);
            let processed = PROCESSING.process(&file, Source::Pdf, &settings, &Stop::default());
            let processed = processed.unwrap();
            let report = processed.report.to_string();
            assert_eq!(processed.text, sentence, "{report}");
            assert!(processed.archive.is_none(), "{report}");
            assert!(report.contains("does not contain Lost"), "{report}");
        }
    }
}
