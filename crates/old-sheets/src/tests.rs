//! Files that are built here record by record.

use depaper_test_documents::old_sheet::{self as files, Shape as Drawn, record};

use super::*;

fn book(globals: &[u8], sheets: &[files::Sheet]) -> Book {
    let records = files::workbook(globals, sheets);
    read(&files::file(&records)).unwrap()
}

fn sheet(records: &[Vec<u8>]) -> files::Sheet {
    files::Sheet {
        name: "One".into(),
        records: records.concat(),
        ..files::Sheet::default()
    }
}

/// The only sheet of a file with these records.
fn read_sheet(records: &[Vec<u8>]) -> Sheet {
    let mut book = book(&files::globals(&[]), &[sheet(records)]);
    assert!(!book.is_damaged);
    book.sheets.remove(0)
}

fn texts(sheet: &Sheet) -> Vec<(Form, &str)> {
    let shapes = sheet.shapes.iter();
    shapes.map(|it| (it.form, it.text.as_str())).collect()
}

#[test]
fn a_table_has_all_parts_around_its_cells() {
    let book = read(&files::table().content).unwrap();
    assert!(!book.is_damaged && !book.has_macros && !book.has_objects && !book.is_old);
    let names = book
        .sheets
        .iter()
        .map(|it| (it.name.as_str(), it.is_visible));
    let names: Vec<_> = names.collect();
    assert_eq!(names, [("First", true), ("Second", true), ("Third", false)]);
    let first = &book.sheets[0];
    assert_eq!(first.page.paper, Some(9));
    let headers = ["&CHeaderword", "&CFooterword"].map(String::from);
    assert_eq!(first.page.headers.all, headers);
    assert_eq!(first.columns, [(0, 2, 22.0)]);
    let comment = Comment {
        cell: (0, 1),
        author: "Max Muster".into(),
        text: "Commentword".into(),
    };
    assert_eq!(first.comments, [comment]);
    let link = Link {
        first: (11, 0),
        last: (11, 0),
        address: Some("https://example.com/".into()),
        place: None,
    };
    assert_eq!(first.links, [link]);
    // The first cell of the formula is no surprise for a reader of cells.
    let result = ((10, 1), Value::Text("Arraytwo".into()));
    assert_eq!(first.results, [result]);
    let expected = [
        (Form::TextBox, "Boxword"),
        (Form::Picture, ""),
        (Form::Chart, "Chartword\n"),
    ];
    assert_eq!(texts(first), expected);
    let picture = first.shapes[1].picture.as_ref().unwrap();
    assert_eq!(picture.format, Format::Png);
    assert!(picture.content.starts_with(b"\x89PNG"));
    let corner = |column, row| Corner {
        column,
        row,
        ..Corner::default()
    };
    let place = first.shapes[0].place.unwrap();
    assert_eq!((place.start, place.end), (corner(0, 13), corner(1, 17)));
    let letters = &first.shapes[0].letters;
    assert_eq!(
        (letters.name.as_deref(), letters.size),
        (Some("Arial"), Some(14.0))
    );
}

/// The numbers of a sheet with other settings under a name are not those of the
/// sheet.
#[test]
fn saved_views_do_not_change_the_page() {
    let read = read_sheet(&[
        files::page(9, "Real", ""),
        record(0x01aa, &[0; 64]),
        files::page(1, "Other", ""),
        record(0x01ab, &[1, 0]),
    ]);
    assert_eq!(read.page.paper, Some(9));
    assert_eq!(read.page.headers.all[0], "Real");
}

#[test]
fn a_chart_sheet_has_the_words_of_its_boxes() {
    let boxes = files::shapes(&[Drawn {
        object: files::TEXT_BOX,
        form: 202,
        text: "Boxword",
        ..Drawn::default()
    }]);
    let chart = files::Sheet {
        kind: 2,
        ..sheet(&[files::name_in_chart("Titleword"), boxes])
    };
    let book = book(&files::globals(&[]), &[chart]);
    let sheet = &book.sheets[0];
    assert_eq!(sheet.kind, Kind::Chart);
    assert_eq!(sheet.words, ["Titleword"]);
    assert_eq!(texts(sheet), [(Form::TextBox, "Boxword")]);
}

/// Another program deleted the comment, and left its box.
#[test]
fn a_comment_without_a_cell_keeps_its_words() {
    let comment = Drawn {
        object: files::COMMENT,
        form: 202,
        text: "Lonelyword",
        ..Drawn::default()
    };
    let read = read_sheet(&[files::shapes(&[comment])]);
    assert_eq!(read.words, ["Lonelyword"]);
    assert_eq!((read.comments.len(), read.shapes.len()), (0, 0));
}

/// A title in bold letters does not make the whole text bold.
#[test]
fn a_text_has_the_font_of_most_letters() {
    let shape = Drawn {
        object: files::TEXT_BOX,
        form: 202,
        ..Drawn::default()
    };
    let text = "Title and more words";
    let letters: Vec<_> = text.encode_utf16().collect();
    let head = [0x0212, 0, 0, 0, 0, 20, 24, 0, 0];
    let fonts = [0, 0, 0, 0, 5, 1, 0, 0, 20, 0, 0, 0];
    let read = read_sheet(&[
        files::shapes(&[shape]),
        record(0x01b6, &files::numbers(&head)),
        record(0x003c, &[vec![1], files::numbers(&letters)].concat()),
        record(0x003c, &files::numbers(&fonts)),
    ]);
    let letters = &read.shapes[0].letters;
    assert_eq!((letters.size, letters.is_bold), (Some(10.0), false));
    assert_eq!(letters.color, None);
}

#[test]
fn letters_have_the_color_of_their_font() {
    let read = read_sheet(&[files::shapes(&[Drawn {
        object: files::TEXT_BOX,
        form: 202,
        text: "Title",
        font: files::WHITE,
        ..Drawn::default()
    }])]);
    let color = read.shapes[0].letters.color;
    assert_eq!(color, Some(Color::Palette(9)));
}

#[test]
fn a_long_text_goes_over_several_records() {
    let long = "Wörter ".repeat(3_000);
    let long: &'static str = long.leak();
    let shape = Drawn {
        object: files::TEXT_BOX,
        form: 202,
        text: long,
        ..Drawn::default()
    };
    // The builder cuts the text without the byte that each part begins with, so
    // the parts are made here.
    let letters: Vec<_> = long.encode_utf16().collect();
    let mut records = files::shapes(&[Drawn { text: "", ..shape }]);
    let count = letters.len() as u16;
    records.extend(record(
        0x01b6,
        &files::numbers(&[0x0212, 0, 0, 0, 0, count, 16, 0, 0]),
    ));
    for part in letters.chunks(4_000) {
        let part = [vec![1], files::numbers(part)].concat();
        records.extend(record(0x003c, &part));
    }
    records.extend(record(
        0x003c,
        &files::numbers(&[0, 0, 0, 0, count, 0, 0, 0]),
    ));
    let read = read_sheet(&[records]);
    assert_eq!(texts(&read), [(Form::TextBox, long)]);
}

/// Excel writes a drawing with many shapes like this.
#[test]
fn a_drawing_goes_on_behind_objects_texts_and_charts() {
    let shape = |object, form, text| Drawn {
        object,
        form,
        cells: [0, 0, 1, 1],
        text,
        ..Drawn::default()
    };
    let chart = Drawn {
        chart: files::chart(&["Chartword"]),
        ..shape(files::CHART, 201, "")
    };
    let records = files::shapes(&[
        shape(files::TEXT_BOX, 202, "Boxone"),
        shape(files::TEXT_BOX, 202, "Boxtwo"),
        chart,
        shape(files::TEXT_BOX, 1, ""),
        shape(files::TEXT_BOX, 202, "Boxthree"),
    ]);
    let mut changed = Vec::new();
    let mut left = &records[..];
    while let [first, second, low, high, ..] = *left {
        let kind = [first, second];
        let is_drawing = kind == 0x00ec_u16.to_le_bytes() && !changed.is_empty();
        changed.extend(if is_drawing { [0x3c, 0] } else { kind });
        let end = 4 + usize::from(u16::from_le_bytes([low, high]));
        changed.extend(&left[2..end]);
        left = &left[end..];
    }
    let [as_records, behind] = [records, changed].map(|records| read_sheet(&[records]));
    assert_eq!(as_records.shapes.len(), 5);
    assert!(as_records.shapes.iter().all(|shape| shape.place.is_some()));
    assert_eq!(behind.shapes, as_records.shapes);
}

#[test]
fn macros_and_objects_are_seen_by_their_folders() {
    let records = files::workbook(&files::globals(&[]), &[sheet(&[])]);
    let with = |folder: &str| {
        let parts = [("Workbook", &records[..]), (folder, b"")];
        let book = read(&depaper_test_documents::office::compound_files(&parts)).unwrap();
        (book.has_macros, book.has_objects)
    };
    assert_eq!(with("_VBA_PROJECT_CUR/"), (true, false));
    assert_eq!(with("MBD0001A2B3/"), (false, true));
    assert_eq!(with("Other/"), (false, false));
}

#[test]
fn a_sheet_with_a_macro_is_no_table() {
    let read = book(
        &files::globals(&[]),
        &[files::Sheet {
            kind: 1,
            ..sheet(&[])
        }],
    );
    assert!(read.has_macros);
    assert_eq!(read.sheets[0].kind, Kind::Macro);
}

/// Another reader refuses these names, so it gets the same sheets under others.
#[test]
fn a_file_can_have_names_that_are_allowed() {
    let long = "x".repeat(32);
    let names = [
        "a/b", "Usual", &long, "", "usual", "Sheet2", "'x", "history",
    ];
    let named = |name: &str| files::Sheet {
        name: name.into(),
        ..sheet(&[files::name_in_chart(name)])
    };
    let globals = files::globals(&["Word"]);
    let content = files::file(&files::workbook(&globals, &names.map(named)));
    let book = read(&content).unwrap();
    let allowed = [
        "Sheet1", "Usual", "Sheet3", "Sheet4", "Sheet5", "Sheet2", "Sheet6", "Sheet7",
    ];
    let words = |name: &str| Vec::from_iter((!name.is_empty()).then(|| name.to_owned()));
    let found = book.sheets.iter();
    let found = found.map(|it| (&*it.name, &*it.allowed_name, it.words.clone()));
    let expected = names.iter().zip(allowed);
    let expected = expected.map(|(name, allowed)| (*name, allowed, words(name)));
    assert!(found.eq(expected));

    let changed = with_allowed_names(&content).unwrap();
    let again = read(&changed).unwrap();
    assert!(!again.is_damaged);
    let found = again.sheets.iter();
    let found = found.map(|it| (&*it.name, it.words.clone()));
    let expected = allowed.iter().zip(names);
    assert!(found.eq(expected.map(|(allowed, name)| (*allowed, words(name)))));
    assert_eq!(with_allowed_names(&changed), None);
    assert_eq!(with_allowed_names(b""), None);
}

#[test]
fn other_files_have_a_reason() {
    assert_eq!(read(b""), Err(Error::NoBook));
    assert_eq!(read(b"Name;Amount"), Err(Error::NoBook));
    // Excel 95 has another number for its version.
    let old = record(0x0809, &files::numbers(&[0x0500, 5, 0, 0]));
    assert_eq!(read(&files::file(&old)), Err(Error::NoBook));
    let secret = files::workbook(&record(0x002f, &[0; 6]), &[sheet(&[])]);
    assert_eq!(read(&files::file(&secret)), Err(Error::Password));
}

/// Each end of the file is an end that a broken disk can make.
#[test]
fn a_file_that_ends_early_is_damaged() {
    let whole = files::workbook(&files::all_globals(), &files::sheets());
    for end in (20..whole.len()).step_by(7) {
        let Ok(book) = of_stream(&whole[..end]) else {
            continue;
        };
        assert!(book.is_damaged, "{end}");
    }
    assert!(!of_stream(&whole).unwrap().is_damaged);
}

/// Every byte is changed once. The reader may say anything, but it ends.
#[test]
fn a_changed_byte_stops_nothing() {
    let whole = files::workbook(&files::all_globals(), &files::sheets());
    for place in 0..whole.len() {
        for value in [0, 1, 0x7f, 0xff] {
            let mut changed = whole.clone();
            changed[place] = value;
            let _ = of_stream(&changed);
        }
    }
}

/// Groups inside each other, more than a call can go down.
#[test]
fn deep_groups_end() {
    let mut group = Vec::new();
    for _ in 0..20_000 {
        let length = (group.len() as u32).to_le_bytes();
        // From the inside to the outside, with the head in front at the end.
        group.extend(length.into_iter().rev());
        group.extend([0xf0, 0x03, 0, 0x0f]);
    }
    group.reverse();
    let read = read_sheet(&[record(0x00ec, &group)]);
    assert_eq!(read.shapes, []);
}

/// A thousand sheets that all stand at the same place, with many records.
#[test]
fn many_sheets_at_one_place_have_one_limit() {
    let one = sheet(&vec![record(0x0203, &[0; 14]); 50_000]);
    let whole = files::workbook(&files::globals(&[]), &[one]);
    // The entry of the sheet, which is the last one in the list.
    let start = whole.windows(2).position(|it| it == [0x85, 0]).unwrap();
    let length = 4 + usize::from(whole[start + 2]);
    let entry = &whole[start..start + length];
    let place = u32::from_le_bytes(entry[4..8].try_into().unwrap());
    let mut many = entry.to_vec();
    many[4..8].copy_from_slice(&(place + 1_999 * length as u32).to_le_bytes());
    let end = start + length;
    let whole = [&whole[..start], &many.repeat(2_000), &whole[end..]].concat();
    let start = std::time::Instant::now();
    let book = of_stream(&whole).unwrap();
    assert!(book.is_damaged);
    assert_eq!(book.sheets.len(), 2_000);
    assert!(start.elapsed().as_secs() < 30);
}
