//! A table in the form of Excel 97 to 2003 ([MS-XLS] and [MS-ODRAW]), made
//! record by record.

use crate::office::{LANGUAGES, compound_files, picture};

/// A longer record goes on in the records behind it.
const LONGEST: usize = 8_224;

const START: u16 = 0x0809;
const END: u16 = 0x000a;
const REST: u16 = 0x003c;
const DRAWING: u16 = 0x00ec;

/// The numbers of the kinds of objects.
pub const CHART: u16 = 5;
pub const TEXT_BOX: u16 = 6;
pub const BUTTON: u16 = 7;
pub const PICTURE: u16 = 8;
pub const COMMENT: u16 = 0x19;

/// The table of [`table`], and the words that a reader finds in it.
#[derive(Clone, Debug)]
pub struct OldTable {
    pub content: Vec<u8>,
    /// The words that the pages show.
    pub shown: Vec<&'static str>,
    /// The words that only the text has.
    pub hidden: Vec<&'static str>,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    /// 0 for a table, 1 for a macro and 2 for a chart.
    pub kind: u8,
    pub is_hidden: bool,
    pub records: Vec<u8>,
}

/// Something that stands on the cells.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub object: u16,
    /// The number of the form, for example 202 for a text box.
    pub form: u16,
    pub settings: Vec<(u16, u32)>,
    /// The first cell and the last one, as column and row.
    pub cells: [u16; 4],
    pub text: &'static str,
    /// The number of a font from [`globals`].
    pub font: u16,
    /// The records of a chart.
    pub chart: Vec<u8>,
    /// For a group: how many of the next shapes belong to it, and the area that
    /// their places count in.
    pub group: Option<(usize, [i32; 4])>,
    /// For a shape in a group: its place there. It has no cells.
    pub part: Option<[i32; 4]>,
}

#[must_use]
pub fn record(kind: u16, body: &[u8]) -> Vec<u8> {
    let one = |kind: u16, body: &[u8]| {
        let head = [kind.to_le_bytes(), (body.len() as u16).to_le_bytes()];
        [&head.concat(), body].concat()
    };
    let mut parts = body.chunks(LONGEST);
    let mut record = one(kind, parts.next().unwrap_or_default());
    for part in parts {
        record.extend(one(REST, part));
    }
    record
}

#[must_use]
pub fn numbers(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|it| it.to_le_bytes()).collect()
}

/// A text with its length in 16 bits.
#[must_use]
pub fn text(text: &str) -> Vec<u8> {
    let letters: Vec<_> = text.encode_utf16().collect();
    [numbers(&[letters.len() as u16]), wide(&letters)].concat()
}

/// A text with its length in 8 bits.
fn short_text(text: &str) -> Vec<u8> {
    let letters: Vec<_> = text.encode_utf16().collect();
    [vec![letters.len() as u8], wide(&letters)].concat()
}

/// The byte in front says that a letter has 16 bits.
fn wide(letters: &[u16]) -> Vec<u8> {
    [vec![1], numbers(letters)].concat()
}

fn start(kind: u16) -> Vec<u8> {
    record(
        START,
        &numbers(&[0x0600, kind, 0x0dbb, 0x07cc, 0, 0, 0x0306, 0]),
    )
}

/// The records of a whole file. `globals` stands in front of the list of sheets.
#[must_use]
pub fn workbook(globals: &[u8], sheets: &[Sheet]) -> Vec<u8> {
    let list = |places: &[u32]| -> Vec<u8> {
        let sheets = sheets.iter().zip(places);
        let entry = sheets.map(|(sheet, place)| {
            let state = [sheet.is_hidden.into(), sheet.kind];
            let body = [&place.to_le_bytes(), &state[..], &short_text(&sheet.name)];
            record(0x0085, &body.concat())
        });
        entry.flatten().collect()
    };
    let head = |places: &[u32]| {
        let parts = [start(0x0005), globals.to_vec(), list(places)];
        [parts.concat(), record(END, b"")].concat()
    };
    let bodies: Vec<_> = sheets
        .iter()
        .map(|sheet| {
            let form = if sheet.kind == 2 { 0x0020 } else { 0x0010 };
            [start(form), sheet.records.clone(), record(END, b"")].concat()
        })
        .collect();
    let mut place = head(&vec![0; sheets.len()]).len();
    let places: Vec<_> = bodies
        .iter()
        .map(|body| {
            let start = place as u32;
            place += body.len();
            start
        })
        .collect();
    [head(&places), bodies.concat()].concat()
}

/// One record of a drawing. It has another form than those of Excel.
#[must_use]
pub fn drawn(form: u16, kind: u16, body: &[u8]) -> Vec<u8> {
    let mut record = numbers(&[form, kind]);
    record.extend((body.len() as u32).to_le_bytes());
    record.extend(body);
    record
}

const CONTAINER: u16 = 0xf;

/// The records for the shapes of a sheet. The drawing goes over many records,
/// and those of the objects stand between them.
#[must_use]
pub fn shapes(shapes: &[Shape]) -> Vec<u8> {
    let head = |number: usize, form: u16, flags: u32| {
        let body = [1024 + number as u32, flags].map(u32::to_le_bytes).concat();
        drawn(form << 4 | 2, 0xf00a, &body)
    };
    // The sheet itself is the first shape.
    let first = [drawn(1, 0xf009, &[0; 16]), head(0, 0, 5)].concat();
    let mut pieces = vec![drawn(CONTAINER, 0xf004, &first)];
    let mut behind = vec![Vec::new()];
    let mut starts = Vec::new();
    for (number, shape) in (1..).zip(shapes) {
        let settings: Vec<u8> = shape
            .settings
            .iter()
            .flat_map(|(key, value)| [numbers(&[*key]), value.to_le_bytes().to_vec()].concat())
            .collect();
        let settings = drawn((shape.settings.len() as u16) << 4 | 3, 0xf00b, &settings);
        let [left, top, right, bottom] = shape.cells;
        let place = numbers(&[2, left, 0, top, 0, right, 0, bottom, 0]);
        let area = |area: [i32; 4]| area.map(i32::to_le_bytes).concat();
        let body = [
            shape
                .group
                .map_or(Vec::new(), |group| drawn(1, 0xf009, &area(group.1))),
            head(
                number,
                shape.form,
                0x0a00 | u32::from(shape.group.is_some()),
            ),
            settings,
            shape.part.map_or_else(
                || drawn(0, 0xf010, &place),
                |part| drawn(0, 0xf00f, &area(part)),
            ),
            drawn(0, 0xf011, b""),
        ];
        let mark = drawn(0, 0xf00d, b"");
        let length = if shape.text.is_empty() { 0 } else { mark.len() };
        let mut whole = drawn(CONTAINER, 0xf004, &body.concat());
        let size = (whole.len() - 8 + length) as u32;
        whole[4..8].copy_from_slice(&size.to_le_bytes());
        starts.push(pieces.len());
        pieces.push(whole);
        let mut object = numbers(&[0x15, 0x12, shape.object, number as u16, 0x4011]);
        object.extend([0; 12 + 4]);
        behind.push([record(0x005d, &object), shape.chart.clone()].concat());
        if !shape.text.is_empty() {
            pieces.push(mark);
            behind.push(shape_text(shape.text, shape.font));
        }
    }
    for (number, shape) in shapes.iter().enumerate() {
        let Some((parts, _)) = shape.group else {
            continue;
        };
        let end = starts.get(number + 1 + parts).copied();
        let own = starts[number]..end.unwrap_or(pieces.len());
        let length: usize = pieces[own.clone()].iter().map(Vec::len).sum();
        let mut whole = numbers(&[CONTAINER, 0xf003]);
        whole.extend((length as u32).to_le_bytes());
        whole.append(&mut pieces[own.start]);
        pieces[own.start] = whole;
    }
    let length: usize = pieces.iter().map(Vec::len).sum();
    let group = numbers(&[CONTAINER, 0xf003]);
    let group = [group, (length as u32).to_le_bytes().to_vec()].concat();
    let count = [shapes.len() as u32 + 1, 1024 + shapes.len() as u32];
    let sheet = drawn(1 << 4, 0xf008, &count.map(u32::to_le_bytes).concat());
    let length = length + group.len() + sheet.len();
    let all = numbers(&[CONTAINER, 0xf002]);
    let all = [all, (length as u32).to_le_bytes().to_vec(), sheet, group].concat();
    // The first piece alone would have no object behind it.
    let first = pieces.remove(0);
    behind.remove(0);
    let Some(next) = pieces.first_mut() else {
        return record(DRAWING, &[all, first].concat());
    };
    *next = [all, first, next.clone()].concat();
    let pieces = pieces.iter().map(|piece| record(DRAWING, piece));
    let records = pieces.zip(behind).flat_map(<[Vec<u8>; 2]>::from);
    records.collect::<Vec<_>>().concat()
}

fn shape_text(text: &str, font: u16) -> Vec<u8> {
    let letters: Vec<_> = text.encode_utf16().collect();
    // At the left and at the top.
    let head = [0x0212, 0, 0, 0, 0, letters.len() as u16, 16, 0, 0];
    let fonts = numbers(&[0, font, 0, 0, letters.len() as u16, 0, 0, 0]);
    [
        record(0x01b6, &numbers(&head)),
        record(REST, &wide(&letters)),
        record(REST, &fonts),
    ]
    .concat()
}

/// The records for the pictures of a file. A shape names them with the setting
/// 0x4104, from 1.
#[must_use]
pub fn pictures(pictures: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let stored = pictures.iter().map(|(instance, kind, content)| {
        let body = [&[7; 16], &[0xff][..], content].concat();
        let picture = drawn(instance << 4, *kind, &body);
        drawn(6 << 4 | 2, 0xf007, &[vec![0; 36], picture].concat())
    });
    let stored: Vec<u8> = stored.flatten().collect();
    let store = drawn((pictures.len() as u16) << 4 | CONTAINER, 0xf001, &stored);
    let head = drawn(0, 0xf006, &[0; 24]);
    let group = drawn(CONTAINER, 0xf000, &[head, store].concat());
    record(0x00eb, &group)
}

/// The number of a font. No font has the number 4.
pub const WHITE: u16 = 6;

/// The fonts and forms that each file has, and the words of its cells. The form
/// with the number 16 is for a date, and the font [`WHITE`] has white letters.
#[must_use]
pub fn globals(words: &[&str]) -> Vec<u8> {
    const USUAL: u16 = 0x7fff;
    let font = |size: u16, weight: u16, color: u16| {
        let body = numbers(&[size * 20, 0, color, weight, 0, 0, 0]);
        record(0x0031, &[body, short_text("Arial")].concat())
    };
    let form = |number: u16, flags: u16| {
        let body = numbers(&[0, number, flags, 0x0020, 0, 0, 0, 0, 0, 0x20c0]);
        record(0x00e0, &body)
    };
    let date = [numbers(&[164]), text("yyyy\\-mm\\-dd")].concat();
    let count = (words.len() as u32).to_le_bytes();
    let words = words.iter().flat_map(|word| text(word));
    let words: Vec<u8> = [count, count].concat().into_iter().chain(words).collect();
    let mut globals = vec![record(0x0042, &numbers(&[1200]))];
    globals.push(font(14, 700, USUAL));
    globals.extend(vec![font(10, 400, USUAL); 4]);
    globals.push(font(10, 400, 9));
    globals.push(record(0x041e, &date));
    globals.extend(vec![form(0, 0xfff5); 15]);
    globals.extend([form(0, 1), form(164, 1)]);
    globals.push(record(0x00fc, &words));
    globals.concat()
}

/// A cell with one of the words from [`globals`].
#[must_use]
pub fn word(row: u16, column: u16, number: u16) -> Vec<u8> {
    record(0x00fd, &numbers(&[row, column, 15, number, 0]))
}

#[must_use]
pub fn number(row: u16, column: u16, form: u16, value: f64) -> Vec<u8> {
    let cell = numbers(&[row, column, form]);
    record(0x0203, &[&cell[..], &value.to_le_bytes()].concat())
}

/// The bytes of a result that is a text. The text stands in its own record.
pub const TEXT_BEHIND: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xff, 0xff];

/// A cell with a formula and the result that the file has for it.
#[must_use]
pub fn formula(row: u16, column: u16, result: [u8; 8], formula: &[u8]) -> Vec<u8> {
    let cell = numbers(&[row, column, 15]);
    let length = numbers(&[0, 0, 0, formula.len() as u16]);
    record(0x0006, &[&cell, &result[..], &length, formula].concat())
}

/// The paper, a header and a footer.
#[must_use]
pub fn page(paper: u16, header: &str, footer: &str) -> Vec<u8> {
    let half = 0.5_f64.to_le_bytes();
    let setup = numbers(&[paper, 100, 1, 1, 1, 0x0002, 600, 600]);
    [
        record(0x0014, &text(header)),
        record(0x0015, &text(footer)),
        record(0x00a1, &[&setup[..], &half, &half, &numbers(&[1])].concat()),
    ]
    .concat()
}

/// The sheet lies on its long side, on A4.
#[must_use]
pub fn landscape() -> Vec<u8> {
    let half = 0.5_f64.to_le_bytes();
    let setup = numbers(&[9, 100, 1, 1, 1, 0, 600, 600]);
    let setup = [&setup[..], &half, &half, &numbers(&[1])];
    record(0x00a1, &setup.concat())
}

/// The rows and the columns that begin a new page.
#[must_use]
pub fn breaks(rows: &[u16], columns: &[u16]) -> Vec<u8> {
    let list = |kind: u16, places: &[u16], last: u16| {
        let places = places.iter().flat_map(|place| [*place, 0, last]);
        let places: Vec<_> = std::iter::once(places.clone().count() as u16 / 3)
            .chain(places)
            .collect();
        record(kind, &numbers(&places))
    };
    [list(0x001b, rows, 0xff), list(0x001a, columns, 0xffff)].concat()
}

/// The headers of the pages with an even number and of the first page.
#[must_use]
pub fn other_headers(even: &str, first: &str) -> Vec<u8> {
    let texts = [text(even), text(first)];
    let head = numbers(&[0x089c, 0, 0, 0, 0, 0]);
    let lengths = [even, "", first, ""].map(|text| text.encode_utf16().count() as u16);
    // Both kinds are on.
    let head = [head, vec![0; 16], numbers(&[3]), numbers(&lengths)].concat();
    record(0x089c, &[head, texts.concat()].concat())
}

/// The first cell has another look while its number is below 0.
#[must_use]
pub fn rule() -> Vec<u8> {
    let area = record(0x01b0, &numbers(&[1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]));
    let rule = [&[1, 6][..], &numbers(&[3, 0, 0, 0, 0]), &[0x1e, 0, 0]];
    [area, record(0x01b1, &rule.concat())].concat()
}

/// A name in a chart: its title, an axis or a row of values.
#[must_use]
pub fn name_in_chart(name: &str) -> Vec<u8> {
    record(0x100d, &[numbers(&[0]), short_text(name)].concat())
}

/// A chart that has only names.
#[must_use]
pub fn chart(names: &[&str]) -> Vec<u8> {
    let names: Vec<_> = names.iter().map(|name| name_in_chart(name)).collect();
    [start(0x0020), names.concat(), record(END, b"")].concat()
}

/// The comment of a cell. Its text belongs to the object with this number.
#[must_use]
pub fn comment(row: u16, column: u16, object: u16, author: &str) -> Vec<u8> {
    let head = numbers(&[row, column, 0, object]);
    record(0x001c, &[head, text(author), vec![0]].concat())
}

/// The link of a cell to a page.
#[must_use]
pub fn link(row: u16, column: u16, address: &str) -> Vec<u8> {
    const LINK: [u8; 16] = [
        0xd0, 0xc9, 0xea, 0x79, 0xf9, 0xba, 0xce, 0x11, 0x8c, 0x82, 0, 0xaa, 0, 0x4b, 0xa9, 0x0b,
    ];
    let mut address: Vec<_> = address.encode_utf16().collect();
    address.push(0);
    let mut kind = LINK;
    kind[0] = 0xe0;
    let body = [
        numbers(&[row, row, column, column]),
        LINK.to_vec(),
        [2_u32, 3].map(u32::to_le_bytes).concat(),
        kind.to_vec(),
        (address.len() as u32 * 2).to_le_bytes().to_vec(),
        numbers(&address),
    ];
    record(0x01b8, &body.concat())
}

/// A table with the same words as [`crate::office::xlsx`]. It has in addition what
/// stands on the cells: a comment, a text box, a picture and a chart.
#[must_use]
pub fn table() -> OldTable {
    let content = file(&workbook(&all_globals(), &sheets()));
    let mut shown = vec![
        "Headingword",
        "Amountword",
        "Dateword",
        "2013-12-23",
        "Resultword",
        "4711",
        "Arrayone",
        "Arraytwo",
        "Linkword",
        "Boxword",
        "Secondsheet",
        "Headerword",
        "Footerword",
    ];
    shown.extend(LANGUAGES);
    OldTable {
        content,
        shown,
        hidden: vec!["Hiddensheet", "Commentword", "Muster", "Chartword"],
    }
}

/// The file around the records, with a title and an author.
#[must_use]
pub fn file(records: &[u8]) -> Vec<u8> {
    compound_files(&[
        ("Workbook", records),
        ("\u{5}SummaryInformation", &properties()),
    ])
}

/// The records of [`table`] in front of the list of sheets.
#[must_use]
pub fn all_globals() -> Vec<u8> {
    let words = [
        "Headingword",
        "Amountword",
        "Dateword",
        "Resultword",
        "Linkword",
        "Secondsheet",
        "Hiddensheet",
    ];
    let words = [&words[..], &LANGUAGES].concat();
    [globals(&words), pictures(&[(0x6e0, 0xf01e, picture())])].concat()
}

/// The sheets of [`table`].
#[must_use]
pub fn sheets() -> Vec<Sheet> {
    let page = page(9, "&CHeaderword", "&CFooterword");
    // From the first column to the third, 22 letters wide.
    let columns = record(0x007d, &numbers(&[0, 2, 22 * 256, 15, 2, 0]));
    // The number 1 plus the number 1. The file has another result, which is the
    // one that its author saw.
    let sum = [0x1e, 1, 0, 0x1e, 1, 0, 0x03];
    // Both cells belong to a formula that begins in the first one.
    let part = [0x01, 10, 0, 0, 0];
    let array = [&numbers(&[10, 10])[..], &[0, 1], &numbers(&[0, 0, 0, 3])];
    let array = [&array.concat()[..], &[0x1e, 1, 0]].concat();
    let mut cells = vec![
        word(0, 0, 0),
        word(0, 1, 1),
        word(1, 0, 2),
        number(1, 1, 16, 41_631.0),
        word(2, 0, 3),
        formula(2, 1, 4_711.0_f64.to_le_bytes(), &sum),
    ];
    let languages = (0..LANGUAGES.len() as u16).map(|index| word(3 + index, 0, 7 + index));
    cells.extend(languages);
    cells.extend([
        formula(10, 0, TEXT_BEHIND, &part),
        record(0x0221, &array),
        record(0x0207, &text("Arrayone")),
        formula(10, 1, TEXT_BEHIND, &part),
        record(0x0207, &text("Arraytwo")),
        word(11, 0, 4),
    ]);
    let shape = |object: u16, form: u16, row: u16| Shape {
        object,
        form,
        cells: [0, row, 1, row + 4],
        ..Shape::default()
    };
    let drawing = shapes(&[
        Shape {
            // Excel shows it when the pointer is on the cell.
            settings: vec![(0x03bf, 0x0002_0002)],
            text: "Commentword",
            ..shape(COMMENT, 202, 0)
        },
        Shape {
            // Neither an area nor a line.
            settings: vec![(0x01bf, 0x0010_0000), (0x01ff, 0x0008_0000)],
            text: "Boxword",
            ..shape(TEXT_BOX, 202, 13)
        },
        Shape {
            settings: vec![(0x4104, 1)],
            ..shape(PICTURE, 75, 18)
        },
        Shape {
            chart: chart(&["Chartword"]),
            ..shape(CHART, 201, 23)
        },
    ]);
    let first = [
        page.clone(),
        columns.clone(),
        cells.concat(),
        drawing,
        comment(0, 1, 1, "Max Muster"),
        link(11, 0, "https://example.com/"),
    ];
    let other = |number: u16| [page.clone(), columns.clone(), word(0, 0, number)].concat();
    let sheet = |name: &str, is_hidden: bool, records: Vec<u8>| Sheet {
        name: name.into(),
        kind: 0,
        is_hidden,
        records,
    };
    vec![
        sheet("First", false, first.concat()),
        sheet("Second", false, other(5)),
        sheet("Third", true, other(6)),
    ]
}

/// The set of values that an old file has about itself ([MS-OLEPS]).
fn properties() -> Vec<u8> {
    const CREATED: i64 = 1_387_793_700;
    const CHANGED: i64 = 1_389_083_400;
    /// The kind and the start of this set of values.
    const SET: [u8; 16] = [
        0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 8, 0, 0x2b, 0x27, 0xb3, 0xd9,
    ];
    let word = |word: &str| {
        let mut letters = word.as_bytes().to_vec();
        letters.push(0);
        let length = letters.len() as u32;
        letters.resize(letters.len().next_multiple_of(4), 0);
        [[30, length].map(u32::to_le_bytes).concat(), letters].concat()
    };
    // Steps of 100 nanoseconds since 1601.
    let time = |seconds: i64| {
        let steps = (seconds + 11_644_473_600) * 10_000_000;
        [&64_u32.to_le_bytes()[..], &steps.to_le_bytes()].concat()
    };
    let values = [
        // The number for UTF-8.
        (1_u32, [2_u32, 65_001].map(u32::to_le_bytes).concat()),
        (2, word("Synthetic table")),
        (4, word("Erika Beispiel")),
        (5, word("invented")),
        (12, time(CREATED)),
        (13, time(CHANGED)),
    ];
    let mut place = 8 + 8 * values.len();
    let mut list = Vec::new();
    for (key, value) in &values {
        list.extend([*key, place as u32].map(u32::to_le_bytes).concat());
        place += value.len();
    }
    let values: Vec<u8> = values.into_iter().flat_map(|(_, value)| value).collect();
    let set = [place as u32, list.len() as u32 / 8].map(u32::to_le_bytes);
    let mut stream = vec![0xfe, 0xff];
    stream.resize(24, 0);
    stream.extend(1_u32.to_le_bytes());
    stream.extend(SET);
    stream.extend(48_u32.to_le_bytes());
    [stream, set.concat(), list, values].concat()
}
