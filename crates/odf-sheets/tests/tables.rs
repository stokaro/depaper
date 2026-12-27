//! Small tables, from the parts of the file to the workbook and its pages.

use std::collections::HashMap;

use depaper_odf_pages::Files;
use depaper_odf_sheets::{Empty, Read, layouts, read};
use gridcraft_core::{CellRef, RangeRef, Value};
use gridcraft_engine::display::cell_text;
use gridcraft_model::{Color, Fill, HAlign, Orientation, Style, Visibility};

struct Parts(HashMap<&'static str, String>);

impl Files for Parts {
    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        self.0.get(name).map(|part| part.clone().into_bytes())
    }
}

/// Counts how often the content of a chart is read.
struct Counted<'a>(Parts, &'a std::cell::Cell<u32>);

impl Files for Counted<'_> {
    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        if name.starts_with("Object") && name.ends_with("content.xml") {
            self.1.set(self.1.get() + 1);
        }
        self.0.read(name)
    }
}

/// Adds the names that every file declares at its start.
fn part(inner: &str) -> String {
    let names = craft_odf::NAMESPACES.iter();
    let names: String = names
        .map(|(prefix, uri)| format!(r#" xmlns:{prefix}="{uri}""#))
        .collect();
    format!("<office:document-content{names}>{inner}</office:document-content>")
}

fn open_with(common: &str, own: &str, sheets: &str) -> Result<Read, Empty> {
    let content = part(&format!(
        "<office:automatic-styles>{own}</office:automatic-styles>\
         <office:body><office:spreadsheet>{sheets}</office:spreadsheet></office:body>"
    ));
    let mut files = Parts([("content.xml", content), ("styles.xml", part(common))].into());
    read(&mut files)
}

/// A file with one sheet.
fn open(styles: &str, rows: &str) -> Read {
    let sheet = format!(r#"<table:table table:name="One">{rows}</table:table>"#);
    open_with("", styles, &sheet).unwrap()
}

fn row(cells: &str) -> String {
    format!("<table:table-row>{cells}</table:table-row>")
}

/// A cell with these attributes and this text.
fn cell(attributes: &str, text: &str) -> String {
    format!("<table:table-cell {attributes}><text:p>{text}</text:p></table:table-cell>")
}

fn number(value: &str, attributes: &str, text: &str) -> String {
    let value = format!(r#"office:value-type="float" office:value="{value}" {attributes}"#);
    cell(&value, text)
}

fn at(place: &str) -> CellRef {
    CellRef::parse(place).unwrap()
}

/// The words that a page shows in a cell.
fn shown(read: &Read, place: &str) -> String {
    let sheet = &read.workbook.sheets[0];
    cell_text(&read.workbook, sheet, at(place))
}

fn style(read: &Read, place: &str) -> Style {
    let cell = read.workbook.sheets[0].cell(at(place)).unwrap();
    read.workbook.styles.get(cell.style).clone()
}

fn cell_style(name: &str, properties: &str) -> String {
    format!(
        r#"<style:style style:name="{name}" style:family="table-cell">{properties}</style:style>"#
    )
}

#[test]
fn a_number_looks_as_the_file_says() {
    let money = r#"<number:number-style style:name="N1"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1"/></number:number-style>
        <style:style style:name="a" style:family="table-cell" style:data-style-name="N1"/>"#;
    let date = r#"office:value-type="date" office:date-value="2013-12-23""#;
    let read = open(
        money,
        &row(&[
            number("1.5", r#"table:style-name="a""#, "1.50"),
            number("1.5", r#"table:style-name="a""#, "1,50 \u{20ac}"),
            number("-0.25", "", "\u{2212}25 %"),
            cell(date, "Monday, 23. Dezember"),
            cell(date, "41631"),
        ]
        .concat()),
    );
    assert_eq!(shown(&read, "A1"), "1.50");
    // The text of the file wins over the form that this program would use.
    assert_eq!(shown(&read, "B1"), "1,50 \u{20ac}");
    assert_eq!(shown(&read, "C1"), "\u{2212}25 %");
    assert_eq!(shown(&read, "D1"), "Monday, 23. Dezember");
    // The number of the day is not the text of a date.
    assert_eq!(shown(&read, "E1"), "2013-12-23");
    // All of them stand on the right side, as numbers do.
    let is_right = |place| {
        let align = style(&read, place).align.h;
        matches!(align, HAlign::Right | HAlign::General)
    };
    assert!(is_right("A1") && is_right("B1") && is_right("D1"));
    assert_eq!(style(&read, "B1").align.h, HAlign::Right);
    assert_eq!(read.lost, Default::default());
}

#[test]
fn a_value_without_a_text_is_still_on_the_page() {
    // LibreOffice 4.2 wrote an empty paragraph for the results of many formulas.
    for text in ["", "<text:p/>", "<text:p> </text:p>"] {
        let only =
            |attributes: &str| format!("<table:table-cell {attributes}>{text}</table:table-cell>");
        let read = open(
            "",
            &row(&[
                only(r#"table:formula="of:=1-1" office:value-type="float" office:value="0""#),
                only(r#"office:value-type="float" office:value="12.5""#),
                only(r#"office:value-type="string" office:string-value="words""#),
                only(r#"office:value-type="boolean" office:boolean-value="true""#),
                only(r#"office:value-type="boolean" office:boolean-value="false""#),
                only(r#"office:value-type="percentage" office:value="0.07""#),
                only(r#"office:value-type="date" office:date-value="2013-12-23""#),
                only(r#"table:formula="of:=CSC(1)" office:value-type="float" office:value="2.49956584045828""#),
                only(r#"office:value-type="float" office:value="12345678901234""#),
                only(r#"office:value-type="float" office:value="0.0000140809865026114""#),
            ]
            .concat()),
        );
        let places = ["A1", "B1", "C1", "D1", "E1", "F1", "G1", "H1", "I1", "J1"];
        let expected = [
            "0",
            "12.5",
            "words",
            "TRUE",
            "FALSE",
            "7%",
            "2013-12-23",
            "2.49956584",
            "12345678901234",
            "1.4081E-05",
        ];
        assert_eq!(places.map(|place| shown(&read, place)), expected, "{text}");
        assert_eq!(read.lost, Default::default());
        assert!(read.texts.is_empty());
    }
}

#[test]
fn a_picture_without_a_size_has_a_line() {
    for size in ["", r#"svg:width="0cm" svg:height="0cm""#] {
        let picture = r#"<draw:image xlink:href="Pictures/logo.png"/>"#;
        let frame = format!("<draw:frame {size}>{picture}</draw:frame>");
        let rows = format!("<table:table-cell>{frame}</table:table-cell>");
        assert_eq!(open("", &row(&rows)).lost.pictures, ["logo.png"], "{size}");
    }
}

#[test]
fn a_zero_for_an_empty_cell_is_not_on_the_page() {
    // All versions of LibreOffice write it in this way, and show nothing.
    let found = r#"table:formula="of:=VLOOKUP(&quot;k&quot;;[.H1:.I1];2;0)""#;
    let zero = r#"office:value-type="float" office:value="0""#;
    let no = r#"office:value-type="boolean" office:boolean-value="false""#;
    let matrix = r#"table:number-matrix-columns-spanned="2" table:number-matrix-rows-spanned="1" table:formula="of:=[.H2:.I2]" office:value-type="float" office:value="5""#;
    let cells = [
        format!("<table:table-cell {zero}><text:p/></table:table-cell>"),
        format!("<table:table-cell {found} {zero}><text:p/></table:table-cell>"),
        format!("<table:table-cell {found} {no}><text:p/></table:table-cell>"),
        cell(matrix, "5"),
        format!("<table:table-cell {zero}><text:p/></table:table-cell>"),
        number("0", "", "0"),
    ];
    let read = open("", &row(&cells.concat()));
    let places = ["A1", "B1", "C1", "D1", "E1", "F1"];
    let expected = ["0", "", "", "5", "", "0"];
    assert_eq!(places.map(|place| shown(&read, place)), expected);
    assert!(read.texts.is_empty());
}

#[test]
fn a_value_that_nobody_can_read_has_a_line() {
    let cells = [
        r#"office:value-type="float" office:value="1,5""#,
        r#"office:value-type="float" office:value="1E400""#,
        r#"office:value-type="date" office:date-value="20131223""#,
        r#"office:value-type="weight" office:value="12""#,
    ];
    let cells =
        cells.map(|value| format!("<table:table-cell {value}><text:p/></table:table-cell>"));
    let read = open("", &row(&(cells.concat() + &number("1,5", "", "1,5 kg"))));
    assert_eq!(read.lost.cells, 4);
    let texts: Vec<_> = read.texts.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, ["1,5", "1E400", "20131223", "12"]);
    assert_eq!(shown(&read, "E1"), "1,5 kg");
}

#[test]
fn a_form_can_hide_a_zero() {
    let common = r#"<office:styles>
        <number:number-style style:name="N1"><number:number number:decimal-places="0" number:min-integer-digits="0"/></number:number-style>
        <number:number-style style:name="N2P0"><number:number number:min-integer-digits="1"/></number:number-style>
        <number:number-style style:name="N2"><number:text/><style:map style:condition="value()&gt;0" style:apply-style-name="N2P0"/></number:number-style>
        <style:style style:name="whole" style:family="table-cell" style:data-style-name="N1"/>
        <style:style style:name="positive" style:family="table-cell" style:data-style-name="N2"/>
        </office:styles>"#;
    let own = r#"<style:style style:name="digits" style:family="table-cell" style:parent-style-name="whole"/>"#;
    let row = |value: &str| {
        let cell = format!(
            r#"<table:table-cell office:value-type="float" office:value="{value}"><text:p/></table:table-cell>"#
        );
        row(&cell.repeat(3))
    };
    let columns = ["digits", "positive", "Default"]
        .map(|style| format!(r#"<table:table-column table:default-cell-style-name="{style}"/>"#));
    let rows = [columns.concat(), row("0"), row("3")].concat();
    let sheet = format!(r#"<table:table table:name="One">{rows}</table:table>"#);
    let read = open_with(common, own, &sheet).unwrap();
    let places = ["A1", "B1", "C1", "A2", "B2", "C2"];
    let expected = ["", "", "0", "3", "3", "3"];
    assert_eq!(places.map(|place| shown(&read, place)), expected);
}

#[test]
fn a_hidden_number_and_a_missing_result_are_not_lost_in_silence() {
    let hidden = r#"<number:number-style style:name="N1"><number:text/></number:number-style>
        <style:style style:name="a" style:family="table-cell" style:data-style-name="N1"/>
        <style:style style:name="b" style:family="table-cell"><style:table-cell-properties style:print-content="false"/></style:style>"#;
    let read = open(
        hidden,
        &row(&[
            r#"<table:table-cell table:formula="of:=[.B1]*2"/>"#.to_owned(),
            cell(
                r#"table:style-name="b" office:value-type="string""#,
                "secret",
            ),
            number("7", "", "7"),
        ]
        .concat()),
    );
    assert_eq!(read.lost.formulas, 1);
    assert_eq!(read.texts, [(0, "secret".to_owned())]);
    assert_eq!(shown(&read, "B1"), "");
    assert_eq!(shown(&read, "C1"), "7");
}

#[test]
fn only_a_formula_that_never_gives_an_empty_text_has_lost_its_result() {
    let formula = |formula: &str, attributes: &str| {
        let attributes = format!(r#"table:formula="of:={formula}" {attributes}"#);
        format!("<table:table-cell {attributes}><text:p/></table:table-cell>")
    };
    let lost = |cells: &[String]| open("", &row(&cells.concat())).lost.formulas;
    // LibreOffice writes an empty text in this way.
    let empty = [
        formula("IF(1;&quot;&quot;;&quot;x&quot;)", ""),
        formula("[.Z1]", ""),
        formula("T(1)", r#"office:value-type="string""#),
        formula(
            "1/0",
            r#"office:value-type="string" office:string-value="""#,
        ),
    ];
    assert_eq!(lost(&empty), 0);
    assert_eq!(lost(&[formula("SUM([.Z1:.Z9])", "")]), 1);
    assert_eq!(lost(&[formula("[.Z1]", r#"office:value-type="float""#)]), 1);
    // The program behind this file calculated nothing.
    let all = [&empty[..], &[formula("1+1", "")]].concat();
    assert_eq!(lost(&all), 3);
}

#[test]
fn a_day_before_march_1900_is_not_another_day() {
    let forms = r#"<number:date-style style:name="N1"><number:day number:style="long"/><number:text>.</number:text><number:month number:style="long"/><number:text>.</number:text><number:year number:style="long"/></number:date-style>
        <number:time-style style:name="N2"><number:hours number:style="long"/><number:text>:</number:text><number:minutes number:style="long"/></number:time-style>
        <style:style style:name="day" style:family="table-cell" style:data-style-name="N1"/>
        <style:style style:name="time" style:family="table-cell" style:data-style-name="N2"/>"#;
    let day = |day: &str| {
        format!(
            r#"<table:table-cell table:style-name="day" office:value-type="date" office:date-value="{day}"/>"#
        )
    };
    let time = |time: &str| {
        format!(
            r#"<table:table-cell table:style-name="time" office:value-type="time" office:time-value="{time}"/>"#
        )
    };
    let cells = [
        day("1789-07-14"),
        day("1899-12-31"),
        day("1900-02-28"),
        day("1900-03-01"),
        day("2013-12-23"),
        time("PT06H30M00S"),
        time("-PT01H30M00S"),
    ];
    let read = open(forms, &row(&cells.concat()));
    let places = ["A1", "B1", "C1", "D1", "E1", "F1", "G1"];
    let expected = [
        "1789-07-14",
        "1899-12-31",
        "1900-02-28",
        "01.03.1900",
        "23.12.2013",
        "06:30",
        "-01:30:00",
    ];
    assert_eq!(places.map(|place| shown(&read, place)), expected);
}

#[test]
fn repeated_cells_have_an_end() {
    let words =
        |attributes: &str| cell(&format!(r#"office:value-type="string" {attributes}"#), "a");
    let read = open(
        "",
        &format!(
            r#"{}<table:table-row table:number-rows-repeated="3">{}</table:table-row>
            <table:table-row table:number-rows-repeated="1048570"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>"#,
            row(r#"<table:table-cell table:number-columns-repeated="2"/>"#),
            words(r#"table:number-columns-repeated="2""#),
        ),
    );
    // The pages begin at the first cell, also if it is empty.
    let used = read.workbook.sheets[0].used_range().unwrap();
    assert_eq!(used, RangeRef::new(at("A1"), at("B4")));
    assert_eq!(
        (shown(&read, "A1"), shown(&read, "A4")),
        (String::new(), "a".to_owned())
    );
    assert_eq!(read.lost.cells, 0);
    // Each row of the paper says the same word very many times.
    let read = open(
        "",
        &format!(
            r#"<table:table-row table:number-rows-repeated="1048576">{}</table:table-row>"#,
            words(r#"table:number-columns-repeated="16384""#)
        ),
    );
    assert_eq!(read.lost.cells, 1_048_576 * 16_384 - 1_000_000);
    assert_eq!(read.workbook.sheets[0].cells.len(), 1_000_000);
}

#[test]
fn joined_cells_notes_and_links_stay() {
    let read = open(
        "",
        &row(concat!(
            r#"<table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="3" office:value-type="string"><text:p>wide</text:p></table:table-cell>"#,
            r#"<table:covered-table-cell/>"#,
            r#"<table:table-cell office:value-type="string"><office:annotation><dc:creator>Ada</dc:creator><text:p>look here</text:p></office:annotation><text:p><text:a xlink:href="https://example.org/">there</text:a></text:p></table:table-cell>"#,
        )),
    );
    let sheet = &read.workbook.sheets[0];
    assert_eq!(sheet.merges, [RangeRef::new(at("A1"), at("B3"))]);
    let note = &sheet.comments[&at("C1")];
    assert_eq!(
        (note.author.as_str(), note.text.as_str()),
        ("Ada", "look here")
    );
    assert_eq!(shown(&read, "C1"), "there");
    assert_eq!(sheet.hyperlinks[&at("C1")].target, "https://example.org/");
}

#[test]
fn rows_and_columns_have_the_size_of_the_file() {
    let styles = r#"<style:style style:name="c" style:family="table-column"><style:table-column-properties style:column-width="7.2cm"/></style:style>
        <style:style style:name="fixed" style:family="table-row"><style:table-row-properties style:row-height="0.5cm" style:use-optimal-row-height="false"/></style:style>
        <style:style style:name="free" style:family="table-row"><style:table-row-properties style:row-height="0.45cm" style:use-optimal-row-height="true"/></style:style>"#;
    let lines = r#"<table:table-cell office:value-type="string"><text:p>one</text:p><text:p>two</text:p><text:p>three</text:p></table:table-cell>"#;
    let read = open(
        styles,
        &format!(
            r#"<table:table-column table:style-name="c"/><table:table-column table:visibility="collapse"/>
            <table:table-row table:style-name="fixed">{lines}</table:table-row>
            <table:table-row table:style-name="free">{lines}</table:table-row>
            <table:table-row table:visibility="collapse">{lines}</table:table-row>"#
        ),
    );
    let sheet = &read.workbook.sheets[0];
    let points = |pixels: f32| f64::from(pixels) * 0.75;
    assert!((points(sheet.col_width(0)) - 204.1).abs() < 0.1);
    assert!(sheet.cols[&1].hidden && sheet.rows[&2].hidden);
    // The author chose this height, so the lines do not change it.
    assert!((points(sheet.row_height(0)) - 14.17).abs() < 0.1);
    assert!(
        points(sheet.row_height(1)) > 30.0,
        "{}",
        sheet.row_height(1)
    );
}

const PAGE: &str = r#"<office:automatic-styles><style:page-layout style:name="p">
    <style:page-layout-properties fo:page-width="29.7cm" fo:page-height="21cm" fo:margin="1cm" style:print-orientation="landscape" style:first-page-number="5" style:scale-to="80%" style:table-centering="horizontal" style:print="objects charts grid"/>
    <style:header-style><style:header-footer-properties fo:min-height="1cm" fo:margin-bottom="0.5cm"/></style:header-style>
    </style:page-layout></office:automatic-styles>
    <office:master-styles><style:master-page style:name="m" style:page-layout-name="p">
    <style:header><style:region-left><text:p>R&amp;D</text:p></style:region-left><style:region-right><text:p>Page <text:page-number>1</text:page-number> of <text:page-count>9</text:page-count></text:p></style:region-right></style:header>
    <style:footer style:display="false"><text:p>nobody sees this</text:p></style:footer>
    </style:master-page></office:master-styles>"#;
const ON_PAGE: &str =
    r#"<style:style style:name="t" style:family="table" style:master-page-name="m"/>"#;

#[test]
fn a_sheet_has_the_paper_of_its_master_page() {
    let cells = row(&number("0", "", "0")) + &row(&number("3", "", "3"));
    let sheet =
        format!(r#"<table:table table:name="One" table:style-name="t">{cells}</table:table>"#);
    let mut read = open_with(PAGE, ON_PAGE, &sheet).unwrap();
    let setup = read.workbook.sheets[0].print.clone();
    assert_eq!(setup.orientation, Orientation::Landscape);
    assert_eq!(
        (setup.scale, setup.center_h, setup.gridlines),
        (80, true, true)
    );
    assert!(setup.header.contains("R&&D"), "{}", setup.header);
    assert!(setup.header.contains("Page &P of &N"), "{}", setup.header);
    assert_eq!(setup.footer, "");
    // The author does not print them.
    assert!(!read.workbook.sheets[0].show_zeros);

    let pages = layouts(&mut read.workbook, &read.prints).layouts;
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    assert!((page.page_w - 841.89).abs() < 0.1 && (page.page_h - 595.28).abs() < 0.1);
    let [left, right, top, bottom, ..] = page.margins;
    assert!((left - 28.35).abs() < 0.1 && (right - 28.35).abs() < 0.1);
    assert!(
        top > 28.35 + 28.0 && (bottom - 28.35).abs() < 0.1,
        "{top} {bottom}"
    );
    // The first page of the sheet has the number 5.
    assert!(
        page.settings.header.contains("&P+4"),
        "{}",
        page.settings.header
    );
}

#[test]
fn a_header_has_the_day_that_the_author_saw() {
    let header = |fields: &str| {
        let common = PAGE.replace("R&amp;D", &format!("On {fields} seen"));
        let cells = row(&number("3", "", "3"));
        let sheet =
            format!(r#"<table:table table:name="One" table:style-name="t">{cells}</table:table>"#);
        let read = open_with(&common, ON_PAGE, &sheet).unwrap();
        read.workbook.sheets[0].print.header.clone()
    };
    let shown = |fields: &str, expected: &str| {
        let header = header(fields);
        assert!(header.contains(&format!("On {expected} seen")), "{header}");
    };
    shown("<text:date>3 May</text:date>", "3 May");
    shown(
        r#"<text:date text:date-value="2013-12-23">00/00/0000</text:date>"#,
        "2013-12-23",
    );
    shown("<text:time>10:15:00</text:time>", "10:15:00");
    // Without a saved one, it is the day of the import, as in LibreOffice.
    shown("<text:date>???</text:date>", "&D");
    shown(
        r#"<text:time text:time-value="0000-00-00">00:00:00</text:time>"#,
        "",
    );
}

#[test]
fn a_page_without_anything_is_left_out() {
    let empty = |count: u32| {
        format!(
            r#"<table:table-row table:number-rows-repeated="{count}"><table:table-cell/></table:table-row>"#
        )
    };
    let colored = r#"<table:table-row table:number-rows-repeated="9"><table:table-cell table:style-name="a"/></table:table-row>"#;
    let word = |word: &str| row(&cell(r#"office:value-type="string""#, word));
    let pages = |look: &str, rows: &str| {
        let mut read = open(&cell_style("a", look), rows);
        let layouts = layouts(&mut read.workbook, &read.prints).layouts;
        assert_eq!(layouts.len(), 1);
        let layout = &layouts[0];
        let rows = layout.pages.iter().map(|page| layout.row_bands[page.0].0);
        rows.collect::<Vec<_>>()
    };
    let ground = r##"<style:table-cell-properties fo:background-color="#ffff00"/>"##;
    let line = r##"<style:table-cell-properties fo:border="1pt solid #000000"/>"##;
    let rows = [
        word("first"),
        empty(60),
        colored.to_owned(),
        empty(60),
        word("last"),
    ]
    .concat();
    let with_line = pages(line, &rows);
    assert_eq!(with_line.len(), 3);
    assert_eq!(pages(ground, &rows), [0, with_line[2]]);
    // The pages begin at the first cell, also if it is empty.
    let late = pages(ground, &(empty(100) + &word("late")));
    assert_eq!(late, [with_line[1]]);
    // A long text goes on over the next page.
    let long = pages(ground, &word(&"word ".repeat(40)));
    assert_eq!(long, [0, 0, 0]);
}

#[test]
fn colored_cells_without_a_value_are_on_the_page_of_a_value() {
    let look = |color: &str| {
        let ground = format!(r#"<style:table-cell-properties fo:background-color="{color}"/>"#);
        cell_style(if color == "#ff0000" { "red" } else { "green" }, &ground)
    };
    let styles = look("#ff0000") + &look("#00ff00");
    let band = r#"<table:table-cell table:style-name="red" table:number-columns-repeated="5"/>"#;
    let word = cell(r#"office:value-type="string""#, "word");
    let sheet = |name: &str, rows: &str| {
        format!(r#"<table:table table:name="{name}">{rows}</table:table>"#)
    };
    let areas = |sheets: &str| {
        let mut read = open_with("", &styles, sheets).unwrap();
        let layouts = layouts(&mut read.workbook, &read.prints).layouts;
        let areas = layouts.iter().map(|layout| (layout.sheet, layout.area.end));
        areas.collect::<Vec<_>>()
    };
    let with_word = sheet("One", &(row(&word) + &row(&(word.clone() + band))));
    let colors = sheet("Two", &(row("<table:table-cell/>") + &row(band)));
    assert_eq!(areas(&with_word), [(0, at("F2"))]);
    // A sheet with nothing but colors has a page only if there is no other one.
    assert_eq!(areas(&(with_word + &colors)), [(0, at("F2"))]);
    assert_eq!(areas(&colors), [(0, at("E2"))]);
}

#[test]
fn columns_that_stand_alone_in_the_file_give_the_same_cells() {
    let lines = r#"<style:table-cell-properties fo:border="1pt solid #000000"/>"#;
    let styles = cell_style("lined", lines) + &cell_style("bare", "");
    let column = |more: &str, style: &str| {
        format!(r#"<table:table-column {more} table:default-cell-style-name="{style}"/>"#)
    };
    let cells = r#"<table:table-cell table:number-columns-repeated="5"/>"#;
    let row = row(&[cells, &cell("", "end")].concat());
    let three = r#"table:number-columns-repeated="3""#;
    let together = [
        column(three, "lined"),
        column("", "bare"),
        column("", "lined"),
    ];
    let alone = [
        column("", "lined").repeat(3),
        column("", "bare"),
        column("", "lined"),
    ];
    let [together, alone] =
        [together, alone].map(|columns| open(&styles, &(columns.concat() + &row)));
    for read in [&together, &alone] {
        assert_eq!(read.lost, Default::default());
        for place in ["A1", "C1", "E1"] {
            assert!(
                style(read, place).borders.top.style != Default::default(),
                "{place}"
            );
        }
        assert!(read.workbook.sheets[0].cell(at("D1")).is_none());
    }
}

#[test]
fn many_columns_with_lines_and_many_rows_have_an_end() {
    let lines = r#"<style:table-cell-properties fo:border="1pt solid #000000"/>"#;
    let styles = cell_style("one", lines) + &cell_style("two", lines);
    // Each row alone gives 16,384 parts, because no two columns are the same.
    let columns = ["one", "two"]
        .map(|style| format!(r#"<table:table-column table:default-cell-style-name="{style}"/>"#));
    let cells = r#"<table:table-cell table:number-columns-repeated="16384"/>"#;
    let rows = row(cells).repeat(70);
    let read = open(&styles, &(columns.concat().repeat(8_192) + &rows));
    assert!(read.lost.is_cut);
}

#[test]
fn the_end_of_a_very_long_text_is_not_on_the_page() {
    let read = open("", &row(&cell("", &("word ".repeat(30_000) + "end"))));
    let Value::Text(shown) = &read.workbook.sheets[0].cell(at("A1")).unwrap().value else {
        panic!("a text");
    };
    assert!(shown.len() <= 100_000);
    assert!(read.lost.is_cut);
    // The rest is in the text of the document.
    let [(0, rest)] = &read.texts[..] else {
        panic!("one text");
    };
    assert_eq!(format!("{shown}{rest}"), "word ".repeat(30_000) + "end");
}

#[test]
fn a_long_text_goes_on_over_the_next_page() {
    let joined = |look: &str| {
        let text = cell(r#"office:value-type="string""#, &"word ".repeat(40));
        let beside =
            r#"<table:table-cell table:style-name="a" table:number-columns-repeated="12"/>"#;
        let mut read = open(
            &cell_style("a", look),
            &row(&(text + beside + &number("1", "", "1"))),
        );
        layouts(&mut read.workbook, &read.prints);
        read.workbook.sheets[0].merges.clone()
    };
    let plain = joined("");
    assert_eq!(plain.len(), 1);
    assert_eq!(plain[0].start, at("A1"));
    assert!(plain[0].end.col > 10, "{plain:?}");
    // A joined cell would hide the colors of the other ones.
    let colored = r##"<style:table-cell-properties fo:background-color="#ffff00"/>"##;
    assert_eq!(joined(colored), []);
}

#[test]
fn a_value_far_away_has_a_page() {
    let empty = |rows: u32| {
        format!(
            r#"<table:table-row table:number-rows-repeated="{rows}"><table:table-cell/></table:table-row>"#
        )
    };
    let word = |word: &str| cell(r#"office:value-type="string""#, word);
    let lines = r##"<style:table-cell-properties fo:border="1pt solid #000000"/>"##;
    let pages = |rows: &str| {
        let mut read = open(&cell_style("a", lines), rows);
        let pages = layouts(&mut read.workbook, &read.prints);
        let layouts = pages.layouts.iter().flat_map(|layout| {
            let pages = layout.pages.iter();
            pages.map(|page| (layout.row_bands[page.0], layout.col_bands[page.1]))
        });
        (layouts.collect::<Vec<_>>(), pages.is_cut)
    };
    // Beyond the pages that GridCraft counts, below and to the right.
    let far = empty(900_000) + &row(&word("low"));
    let (found, is_cut) = pages(&(row(&word("first")) + &far));
    assert_eq!(found.len(), 2);
    assert!((found[1].0.0..=found[1].0.1).contains(&900_001));
    let right = r#"<table:table-cell table:number-columns-repeated="80"/>"#;
    let wide = row(&(word("first") + right + &word("right")));
    let (wide, is_wide_cut) = pages(&(wide + &empty(30_000) + &row(&word("low"))));
    assert_eq!(wide.len(), 3);
    assert!(!is_cut && !is_wide_cut);
    // A row with lines at the end of the sheet is a rest of the program.
    let last = r#"<table:table-row><table:table-cell table:style-name="a"/></table:table-row>"#;
    let (rest, _) = pages(&(row(&word("first")) + &empty(1_048_574) + last));
    assert_eq!(rest.len(), 1);

    let many = row(&word("word")).repeat(3_000).replace(
        "<table:table-row>",
        r#"<table:table-row table:number-rows-repeated="60">"#,
    );
    let (many, is_cut) = pages(&many);
    assert_eq!((many.len(), is_cut), (2_000, true));
}

#[test]
fn a_sheet_that_nobody_prints_has_pages_if_no_other_one_has() {
    let sheet = |name: &str, more: &str| {
        let cells = row(&cell(r#"office:value-type="string""#, "word"));
        format!(r#"<table:table table:name="{name}" {more}>{cells}</table:table>"#)
    };
    let printed = |sheets: &[String]| {
        let mut read = open_with("", "", &sheets.concat()).unwrap();
        let layouts = layouts(&mut read.workbook, &read.prints).layouts;
        layouts.iter().map(|it| it.sheet).collect::<Vec<_>>()
    };
    let no = r#"table:print="false""#;
    let range = r#"table:print="false" table:print-ranges="B.A1:B.A1""#;
    assert_eq!(printed(&[sheet("A", no), sheet("B", no)]), [0, 1]);
    assert_eq!(printed(&[sheet("A", ""), sheet("B", no)]), [0]);
    assert_eq!(printed(&[sheet("A", no), sheet("B", range)]), [1]);
    // The cells of another file that a formula reads.
    let other = sheet("'file:///home/other.ods'#Two", no);
    let read = open_with("", "", &(sheet("A", no) + &other)).unwrap();
    assert_eq!(read.workbook.sheets.len(), 1);
}

#[test]
fn only_the_printed_ranges_are_on_a_page() {
    let cells: String = (1..=9)
        .map(|value: u32| row(&number(&value.to_string(), "", &value.to_string())))
        .collect();
    let sheets = format!(
        r#"<table:table table:name="A b" table:print-ranges="$'A b'.A1:$'A b'.A2 'A b'.A5:'A b'.A6">{cells}</table:table>
        <table:table table:name="No" table:print="false">{cells}</table:table>
        <table:table table:name="All">{cells}</table:table>"#
    );
    let mut read = open_with("", "", &sheets).unwrap();
    let pages = layouts(&mut read.workbook, &read.prints).layouts;
    let areas: Vec<_> = pages.iter().map(|it| (it.sheet, it.area.a1())).collect();
    let all = [(0, "A1:A2"), (0, "A5:A6"), (2, "A1:A9")];
    assert_eq!(areas, all.map(|(sheet, area)| (sheet, area.to_owned())));
}

#[test]
fn colors_that_depend_on_values_come_from_the_numbers() {
    let common = format!(
        "<office:styles>{}</office:styles>",
        cell_style(
            "Bad",
            r##"<style:table-cell-properties fo:background-color="#ff0000"/>"##
        )
    );
    let rule = |value: &str| {
        format!(
            r#"<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="One.A1:One.A2"><calcext:condition calcext:apply-style-name="Bad" calcext:value="{value}" calcext:base-cell-address="One.A1"/></calcext:conditional-format></calcext:conditional-formats>"#
        )
    };
    let sheet = |value: &str| {
        let cells = row(&number("1", "", "one")) + &row(&number("9", "", "nine"));
        format!(
            r#"<table:table table:name="One">{cells}{}</table:table>"#,
            rule(value)
        )
    };
    let read = open_with(&common, "", &sheet("&gt;5")).unwrap();
    let one = &read.workbook.sheets[0];
    assert_eq!(one.cond_formats.len(), 1);
    // The number is there for the rule, and the page still has the text.
    assert_eq!(one.value(at("A2")), Value::Number(9.0));
    assert_eq!(shown(&read, "A2"), "nine");
    assert!(!read.lost.has_rules);
    let read = open_with(&common, "", &sheet("something-new(1)")).unwrap();
    assert!(read.lost.has_rules);

    // Older files and other programs have the rule in the style of the cells.
    let own = r#"<style:style style:name="a" style:family="table-cell"><style:map style:condition="cell-content()&gt;5" style:apply-style-name="Bad" style:base-cell-address="One.A1"/></style:style>"#;
    let cells: String = [1, 9, 10]
        .map(|value| row(&number(&value.to_string(), r#"table:style-name="a""#, "n")))
        .concat();
    let table = format!(r#"<table:table table:name="One">{cells}</table:table>"#);
    let read = open_with(&common, own, &table).unwrap();
    let formats = &read.workbook.sheets[0].cond_formats;
    assert_eq!(formats.len(), 1);
    assert_eq!(formats[0].ranges, [RangeRef::new(at("A1"), at("A3"))]);
    // LibreOffice does not look at them if it finds rules of its own first.
    let read = open_with(&common, own, &(sheet("&gt;5") + &table)).unwrap();
    assert!(read.workbook.sheets[1].cond_formats.is_empty());
}

#[test]
fn letters_without_a_color_are_white_on_a_dark_ground() {
    let ground =
        |color: &str| format!(r#"<style:table-cell-properties fo:background-color="{color}"/>"#);
    let styles = cell_style("dark", &ground("#000080")) + &cell_style("light", &ground("#ffff00"));
    let read = open(
        &styles,
        &row(&[
            cell(r#"table:style-name="dark" office:value-type="string""#, "a"),
            cell(
                r#"table:style-name="light" office:value-type="string""#,
                "b",
            ),
        ]
        .concat()),
    );
    let color = |place| style(&read, place).font.color;
    assert_eq!(color("A1"), Color::rgb(255, 255, 255));
    assert_eq!(color("B1"), Color::Auto);
    let dark = Fill::solid(Color::rgb(0, 0, 0x80));
    assert_eq!(style(&read, "A1").fill, dark);
}

#[test]
fn a_hidden_sheet_is_on_no_page() {
    let styles = r#"<style:style style:name="h" style:family="table"><style:table-properties table:display="false"/></style:style>"#;
    let cells = row(&number("1", "", "1"));
    let hidden =
        format!(r#"<table:table table:name="H" table:style-name="h">{cells}</table:table>"#);
    let seen = format!(r#"<table:table table:name="S">{cells}</table:table>"#);
    let mut read = open_with("", styles, &(hidden.clone() + &seen)).unwrap();
    assert_eq!(read.workbook.sheets[0].visibility, Visibility::Hidden);
    let pages = layouts(&mut read.workbook, &read.prints).layouts;
    assert_eq!(pages.iter().map(|it| it.sheet).collect::<Vec<_>>(), [1]);
    // A file whose sheets are all hidden has a mistake, and not nothing to show.
    let mut read = open_with("", styles, &hidden).unwrap();
    assert_eq!(layouts(&mut read.workbook, &read.prints).layouts.len(), 1);
}

#[test]
fn a_pale_shape_does_not_hide_the_cells() {
    let shape = |opacity: &str| {
        let style = format!(
            r##"<style:style style:name="s" style:family="graphic"><style:graphic-properties
                draw:fill="solid" draw:fill-color="#ffff00" {opacity}/></style:style>"##
        );
        let rect = r#"<table:shapes><draw:rect draw:style-name="s" svg:x="0cm" svg:y="0cm"
            svg:width="3cm" svg:height="1cm"/></table:shapes>"#;
        let read = open(&style, &(rect.to_owned() + &row(&number("1", "", "1"))));
        let shapes = &read.workbook.sheets[0].shapes;
        assert_eq!(shapes.len(), 1);
        (shapes[0].format.no_fill, read.lost.shapes)
    };
    assert_eq!(shape(""), (false, 0));
    assert_eq!(shape(r#"draw:opacity="100%""#), (false, 0));
    assert_eq!(shape(r#"draw:opacity="40%""#), (true, 1));
    assert_eq!(shape(r#"draw:opacity="0%""#), (true, 0));
    assert_eq!(shape(r#"draw:opacity-name="fading""#), (true, 1));
}

#[test]
fn a_logo_on_each_sheet_is_read_once() {
    struct Logo(String, u32);
    impl Files for Logo {
        fn read(&mut self, name: &str) -> Option<Vec<u8>> {
            if name == "content.xml" {
                return Some(self.0.clone().into_bytes());
            }
            (name == "Pictures/logo.png").then_some(())?;
            self.1 += 1;
            let mut logo = std::io::Cursor::new(Vec::new());
            let points = image::RgbaImage::from_pixel(4, 2, image::Rgba([9, 9, 9, 255]));
            points.write_to(&mut logo, image::ImageFormat::Png).ok()?;
            Some(logo.into_inner())
        }
    }
    let sheet = |turn: &str| {
        format!(
            r#"<table:table table:name="s{turn}"><table:shapes>
               <draw:frame svg:width="2cm" svg:height="1cm" {turn}>
               <draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:shapes></table:table>"#
        )
    };
    let turned = r#"draw:transform="rotate (1.5707963) translate (1cm 3cm)""#;
    let sheets = [sheet(""), sheet(""), sheet(turned)].concat();
    let content = part(&format!(
        "<office:body><office:spreadsheet>{sheets}</office:spreadsheet></office:body>"
    ));
    let mut files = Logo(content, 0);
    let read = read(&mut files).unwrap();
    let [first, second, third] = [0, 1, 2].map(|index| &read.workbook.sheets[index].images[0]);
    assert!(std::sync::Arc::ptr_eq(&first.data, &second.data));
    // Another turn is another picture.
    assert!(first.data != third.data);
    assert_eq!(files.1, 2);
}

#[test]
fn the_end_cell_gives_a_picture_its_size() {
    struct WithPicture(String, Vec<u8>);
    impl Files for WithPicture {
        fn read(&mut self, name: &str) -> Option<Vec<u8>> {
            match name {
                "content.xml" => Some(self.0.as_bytes().to_vec()),
                "Pictures/flower.png" => Some(self.1.clone()),
                _ => None,
            }
        }
    }
    let png = image::RgbaImage::from_pixel(2, 1, image::Rgba([34, 67, 25, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    png.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let frame = r#"<draw:frame table:end-cell-address="One.B2">
        <draw:image xlink:href="Pictures/flower.png"/></draw:frame>"#;
    let sheets = format!(
        r#"<office:body><office:spreadsheet><table:table table:name="One">{}{}</table:table>
           </office:spreadsheet></office:body>"#,
        row(&cell("", "A")),
        row(&cell("", "B"))
    )
    .replace("<text:p>A</text:p>", frame);
    let mut file = WithPicture(part(&sheets), bytes.into_inner());
    let opened = read(&mut file).unwrap();
    let sheet = &opened.workbook.sheets[0];
    let image = &sheet.images[0];
    assert_eq!(image.anchor.cell, at("A1"));
    assert_eq!(image.anchor.width, sheet.col_left(2) as f32);
    assert_eq!(image.anchor.height, sheet.row_top(2) as f32);
    assert!(opened.lost.pictures.is_empty());
    file.0 = file.0.replace("One.B2", "Other.B2");
    let opened = read(&mut file).unwrap();
    assert!(opened.workbook.sheets[0].images.is_empty());
    assert_eq!(opened.lost.pictures, ["flower.png"]);
}

#[test]
fn a_picture_whose_data_cannot_be_read_has_its_name_in_the_report() {
    let read = open(
        "",
        r#"<table:shapes>
        <draw:frame svg:width="3cm" svg:height="2cm">
        <draw:image xlink:href="Pictures/oversize.png"/></draw:frame>
        </table:shapes>"#,
    );
    assert!(read.workbook.sheets[0].images.is_empty());
    assert_eq!(read.lost.pictures, ["oversize.png"]);
}

#[test]
fn an_unsupported_text_encoding_is_refused() {
    let declared = r#"<?xml version="1.0" encoding="ISO-8859-1"?>"#;
    let xml = part(
        r#"<office:body><office:spreadsheet><table:table table:name="One"/>
        </office:spreadsheet></office:body>"#,
    );
    let mut files = Parts([("content.xml", format!("{declared}{xml}"))].into());
    assert!(matches!(read(&mut files), Err(Empty::UnsupportedEncoding)));
}

#[test]
fn a_damaged_file_keeps_what_comes_before_the_damage() {
    let whole = part(&format!(
        r#"<office:body><office:spreadsheet><table:table table:name="One">{}</table:table></office:spreadsheet></office:body>"#,
        row(&number("1", "", "1")).repeat(5)
    ));
    let end = whole.rfind("<table:table-row>").unwrap() + 30;
    let mut files = Parts([("content.xml", whole[..end].to_owned())].into());
    let read = read(&mut files).unwrap();
    assert!(read.lost.is_cut);
    assert_eq!(read.workbook.sheets[0].cells.len(), 4);
    // A letter has no sheets.
    let empty = |sheets: &str| open_with("", "", sheets).err();
    assert_eq!(empty("<text:p>words</text:p>"), Some(Empty::NoTables));
    assert_eq!(empty("<text:p>words"), Some(Empty::Damaged));
    let many = "<text:p/>".repeat(1_000_001);
    let many = format!("<table:content-validations>{many}</table:content-validations>");
    assert_eq!(empty(&many), Some(Empty::TooLarge));
    let none = depaper_odf_sheets::read(&mut Parts(HashMap::new()));
    assert_eq!(none.err(), Some(Empty::Damaged));
}

/// A chart of columns. `look` is for the whole chart, and `own` is its own table.
fn chart(look: &str, names: &str, values: &str, own: &str) -> String {
    part(&format!(
        r#"<office:automatic-styles><style:style style:name="p" style:family="chart">
          <style:chart-properties {look}/></style:style></office:automatic-styles>
        <office:body><office:chart><chart:chart chart:class="chart:bar" svg:width="8cm" svg:height="5cm">
          <chart:title><text:p>Rain</text:p></chart:title>
          <chart:plot-area chart:style-name="p"><chart:axis chart:dimension="x">
            <chart:categories table:cell-range-address="{names}"/></chart:axis>
          <chart:axis chart:dimension="y"/>
          <chart:series chart:values-cell-range-address="{values}"/></chart:plot-area>{own}
        </chart:chart></office:chart></office:body>"#
    ))
}

/// A sheet with a chart, and one with these rows behind it.
fn with_chart(chart: String, rows: &str) -> Read {
    let content = part(&format!(
        r##"<office:body><office:spreadsheet><table:table table:name="One"><table:shapes>
          <draw:frame svg:width="8cm" svg:height="5cm"><draw:object xlink:href="./Object 1"/></draw:frame>
        </table:shapes></table:table><table:table table:name="My data">{rows}</table:table>
        </office:spreadsheet></office:body>"##
    ));
    let mut files = Parts([("content.xml", content), ("Object 1/content.xml", chart)].into());
    read(&mut files).unwrap()
}

/// The picture of a chart that has these values in a table of its own.
fn picture_of(values: &[(&str, &str)]) -> Vec<u8> {
    let rows = values
        .iter()
        .map(|(name, value)| row(&[cell("", name), number(value, "", value)].concat()));
    let own = rows.collect::<String>();
    let own = format!(r#"<table:table table:name="local-table">{own}</table:table>"#);
    let last = values.len();
    let places = ["A", "B"].map(|column| format!("local-table.{column}1:.{column}{last}"));
    let read = with_chart(chart("", &places[0], &places[1], &own), "");
    read.workbook.sheets[0].images[0].data.to_vec()
}

#[test]
fn the_grid_is_visible_on_the_default_plot_wall() {
    let source = chart("", "'My data'.A1:.A2", "'My data'.B1:.B2", "");
    let source = source.replace(
        r#"<chart:axis chart:dimension="y"/>"#,
        r#"<chart:axis chart:dimension="y"><chart:grid chart:class="major"/></chart:axis>"#,
    );
    let rows = [("May", "1.5"), ("June", "4")]
        .map(|(name, value)| row(&[cell("", name), number(value, "", value)].concat()));
    let read = with_chart(source, &rows.concat());
    let image = &read.workbook.sheets[0].images[0];
    let pixels = image::load_from_memory(&image.data).unwrap().to_rgba8();
    for color in [0x78, 0xd9] {
        let longest = pixels
            .rows()
            .map(|row| {
                let (mut current, mut longest) = (0, 0);
                for pixel in row {
                    current = if pixel.0 == [color, color, color, 255] {
                        current + 1
                    } else {
                        0
                    };
                    longest = longest.max(current);
                }
                longest
            })
            .max()
            .unwrap_or_default();
        assert!(longest > 30, "color {color:#x}: {longest} pixels");
    }
}

#[test]
fn a_chart_reads_the_cells_of_a_later_sheet() {
    let rows = [("May", "1.5"), ("June", "4")]
        .map(|(name, value)| row(&[cell("", name), number(value, "", value)].concat()));
    let (names, values) = ("'My data'.$A$1:'My data'.$A$2", "'My data'.$B$1:.$B$2");
    let read = with_chart(chart("", names, values, ""), &rows.concat());
    assert_eq!(read.lost, Default::default());
    let images = &read.workbook.sheets[0].images;
    assert_eq!(images.len(), 1);
    assert!(*images[0].data == picture_of(&[("May", "1.5"), ("June", "4")]));
    assert!(*images[0].data != picture_of(&[("May", "4"), ("June", "1.5")]));
    // The page has only a picture of these words.
    let words: Vec<_> = read.texts.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(words, ["Rain", "May", "June"]);
    // The sheet with the chart has a page.
    let mut read = read;
    let pages = layouts(&mut read.workbook, &read.prints).layouts;
    assert!(pages.iter().any(|layout| layout.sheet == 0));
}

#[test]
fn a_chart_has_the_numbers_and_not_their_texts() {
    let rows = [
        row(&[cell("", "A"), number("1.5", "", "1,50 \u{20ac}")].concat()),
        row(&[cell("", "B"), number("1.5", "", "")].concat()),
    ];
    // The second row stands there three times.
    let twice = row(&[cell("", "C"), number("4", "", "4 kg")].concat()).replacen(
        "<table:table-row",
        r#"<table:table-row table:number-rows-repeated="3""#,
        1,
    );
    let (names, values) = (
        "'My data'.A1:'My data'.A5",
        "'My data'.B1:'My data'.B1048576",
    );
    let read = with_chart(chart("", names, values, ""), &(rows.concat() + &twice));
    let expected = [
        ("A", "1.5"),
        ("B", "1.5"),
        ("C", "4"),
        ("C", "4"),
        ("C", "4"),
    ];
    assert!(*read.workbook.sheets[0].images[0].data == picture_of(&expected));
}

#[test]
fn a_chart_shows_hidden_rows_only_if_the_file_wants_it() {
    let filtered = |name: &str, value: &str| {
        let row = row(&[cell("", name), number(value, "", value)].concat());
        row.replacen(
            "<table:table-row",
            r#"<table:table-row table:visibility="filter""#,
            1,
        )
    };
    let rows = [
        row(&[cell("", "A"), number("1", "", "1")].concat()),
        filtered("B", "9"),
        row(&[cell("", "C"), number("3", "", "3")].concat()),
    ];
    let read = |look: &str| {
        let chart = chart(look, "'My data'.A1:.A3", "'My data'.B1:.B3", "");
        let read = with_chart(chart, &rows.concat());
        read.workbook.sheets[0].images[0].data.to_vec()
    };
    let hidden = r#"chart:include-hidden-cells="false""#;
    assert!(read(hidden) == picture_of(&[("A", "1"), ("C", "3")]));
    assert!(read("") == picture_of(&[("A", "1"), ("B", "9"), ("C", "3")]));
}

#[test]
fn a_chart_with_names_on_two_levels_shows_both() {
    let points = [
        ("2023", "Q1", "1"),
        ("", "Q2", "5"),
        ("2024", "Q1", "2"),
        ("", "Q2", "4"),
    ];
    let names = ["2023 Q1", "2023 Q2", "2024 Q1", "2024 Q2"];
    let expected: Vec<_> = names.into_iter().zip(points.map(|it| it.2)).collect();
    let picture = |chart: String, rows: &str| {
        let read = with_chart(chart, rows);
        assert_eq!(read.lost, Default::default());
        read.workbook.sheets[0].images[0].data.to_vec()
    };
    let down = points.map(|(year, quarter, value)| {
        row(&[cell("", year), cell("", quarter), number(value, "", value)].concat())
    });
    let chart_down = chart("", "'My data'.A1:'My data'.B4", "'My data'.C1:.C4", "");
    assert!(picture(chart_down, &down.concat()) == picture_of(&expected));
    let across = [
        row(&points.map(|it| cell("", it.0)).concat()),
        row(&points.map(|it| cell("", it.1)).concat()),
        row(&points.map(|it| number(it.2, "", it.2)).concat()),
    ];
    let chart_across = chart("", "'My data'.A1:'My data'.D2", "'My data'.A3:.D3", "");
    assert!(picture(chart_across, &across.concat()) == picture_of(&expected));
}

#[test]
fn a_chart_with_too_few_names_is_only_in_the_text() {
    let rows = ["A", "B", "C"].map(|it| row(&[cell("", it), number("1", "", "1")].concat()));
    let read = |names: &str| {
        let read = with_chart(chart("", names, "'My data'.B1:.B3", ""), &rows.concat());
        (read.workbook.sheets[0].images.len(), read.lost.objects)
    };
    assert_eq!(read("'My data'.A1:.A3"), (1, 0));
    assert_eq!(read("'My data'.A1:.A2"), (0, 1));
}

#[test]
fn a_chart_can_have_a_name_that_stands_in_no_cell() {
    let rows = row(&[cell("", "A"), number("1", "", "1")].concat());
    let name =
        r#"<chart:series loext:label-string="&quot;Goal &quot;&quot;2025&quot;&quot;&quot;""#;
    let chart = chart("", "'My data'.A1:.A1", "'My data'.B1:.B1", "");
    let read = with_chart(chart.replacen("<chart:series", name, 1), &rows);
    let words: Vec<_> = read.texts.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(words, ["Rain", "Goal \"2025\"", "A"]);
    assert_eq!(read.lost, Default::default());
}

#[test]
fn the_same_chart_in_many_frames_is_read_once() {
    let frame = r#"<draw:frame svg:width="2cm" svg:height="2cm"><draw:object xlink:href="./Object 1"/></draw:frame>"#;
    let shapes = format!("<table:shapes>{}</table:shapes>", frame.repeat(3));
    let sheet = |name: &str| {
        let row = row(&[cell("", "A"), number("1", "", "1")].concat());
        format!(r#"<table:table table:name="{name}">{shapes}{row}</table:table>"#)
    };
    let sheets = [sheet("My data"), sheet("Two")].concat();
    let content = part(&format!(
        "<office:body><office:spreadsheet>{sheets}</office:spreadsheet></office:body>"
    ));
    let mut chart = chart("", "'My data'.A1:.A1", "'My data'.B1:.B1", "");
    let is_read = std::cell::Cell::new(0);
    let mut count = |is_damaged: bool| {
        if is_damaged {
            chart.truncate(chart.find("</chart:plot-area>").unwrap());
        }
        let parts = [
            ("content.xml", content.clone()),
            ("Object 1/content.xml", chart.clone()),
        ];
        let mut files = Counted(Parts(parts.into()), &is_read);
        let found = read(&mut files).unwrap();
        let images = found.workbook.sheets.iter().map(|it| it.images.len());
        (
            images.collect::<Vec<_>>(),
            found.texts.len(),
            found.lost.is_cut,
        )
    };
    assert_eq!(count(false), (vec![3, 3], 2, false));
    assert_eq!(is_read.get(), 1);
    // The end of the part is missing, and a series can stand in it.
    assert_eq!(count(true), (vec![3, 3], 2, true));
}

#[test]
fn a_chart_that_reads_too_much_leaves_nothing_for_the_others() {
    // Each address asks for more cells than a chart can show.
    let rows = row(&number("1", "", "1")).replacen(
        "<table:table-row",
        r#"<table:table-row table:number-rows-repeated="150000""#,
        1,
    );
    let rows = rows + &row(&[cell("", ""), number("2", "", "2")].concat());
    let columns = r#"<table:table-column table:number-columns-repeated="2"/>"#;
    let series = r#"<chart:series chart:values-cell-range-address="'My data'.A1:.B150000"/>"#;
    let chart = chart("", "'My data'.A1:.A2", "'My data'.A1:.A2", "");
    let chart = chart.replacen(
        "<chart:series",
        &format!("{}<chart:series", series.repeat(400)),
        1,
    );
    let start = std::time::Instant::now();
    let read = with_chart(chart, &format!("{columns}{rows}"));
    assert_eq!(
        (read.workbook.sheets[0].images.len(), read.lost.objects),
        (0, 1)
    );
    assert!(read.lost.chart_cell_limit);
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn small_charts_in_cells_have_a_line() {
    let small = "<calcext:sparkline-groups><calcext:sparkline-group><calcext:sparklines>\
        <calcext:sparkline/><calcext:sparkline/></calcext:sparklines></calcext:sparkline-group>\
        </calcext:sparkline-groups>";
    let read = open("", &(row(&number("1", "", "1")) + small));
    assert_eq!(read.lost.sparklines, 2);
}

#[test]
fn a_chart_leaves_out_a_hidden_column() {
    let line = |name: &str, value: &str| {
        row(&[
            cell("", name),
            number("9", "", "9"),
            number(value, "", value),
        ]
        .concat())
    };
    let rows = [line("A", "1"), line("B", "2")].concat();
    let columns = r#"<table:table-column/><table:table-column table:visibility="collapse"/>"#;
    let look = r#"chart:include-hidden-cells="false""#;
    let chart = chart(look, "'My data'.A1:.A2", "'My data'.C1:.C2", "");
    let hidden = r#"<chart:series chart:values-cell-range-address="'My data'.B1:.B2"/>"#;
    let chart = chart.replacen("<chart:series", &format!("{hidden}<chart:series"), 1);
    let read = with_chart(chart, &format!("{columns}{rows}"));
    assert!(*read.workbook.sheets[0].images[0].data == picture_of(&[("A", "1"), ("B", "2")]));
}

#[test]
fn a_chart_without_its_numbers_is_only_in_the_text() {
    let read = with_chart(chart("", "Gone.A1:.A3", "Gone.B1:.B3", ""), "");
    assert!(read.workbook.sheets[0].images.is_empty());
    assert_eq!(read.lost.objects, 1);
    assert_eq!(read.texts, [(0, "Rain".to_owned())]);
}
