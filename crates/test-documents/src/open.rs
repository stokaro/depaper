//! A talk, a drawing and a table in the format OpenDocument, as the parts that
//! are in them. They have one word for each construct, like the files of
//! [`office`](crate::office).

use crate::office::{LANGUAGES, OfficeDocument, Parts, part, picture};

const VERSION: &str = r#"office:version="1.3""#;

/// The prefixes that the parts use.
fn names() -> String {
    let own = [
        "office",
        "style",
        "text",
        "table",
        "drawing",
        "meta",
        "presentation",
        "script",
    ];
    let own = own.map(|name| {
        let prefix = if name == "drawing" { "draw" } else { name };
        format!(r#"xmlns:{prefix}="urn:oasis:names:tc:opendocument:xmlns:{name}:1.0""#)
    });
    let others = [
        ("fo", "xsl-fo-compatible:1.0"),
        ("svg", "svg-compatible:1.0"),
        ("number", "datastyle:1.0"),
        ("of", "of:1.2"),
    ];
    let others = others.map(|(prefix, name)| {
        format!(r#"xmlns:{prefix}="urn:oasis:names:tc:opendocument:xmlns:{name}""#)
    });
    let far = r#"xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0""#;
    [
        own.join(" "),
        others.join(" "),
        far.to_owned(),
        VERSION.to_owned(),
    ]
    .join(" ")
}

/// The parts of a file with these styles and pages.
fn file(kind: &str, title: &str, styles: &str, masters: &str, own: &str, body: &str) -> Parts {
    let names = names();
    let media_type = format!("application/vnd.oasis.opendocument.{kind}");
    let entry = |path: &str, media_type: &str| {
        format!(
            r#"<manifest:file-entry manifest:full-path="{path}" manifest:media-type="{media_type}"/>"#
        )
    };
    let entries = [
        entry("/", &media_type),
        entry("content.xml", "text/xml"),
        entry("styles.xml", "text/xml"),
        entry("meta.xml", "text/xml"),
        entry("Pictures/image1.png", "image/png"),
    ];
    vec![
        ("mimetype".into(), media_type.into_bytes()),
        part(
            "META-INF/manifest.xml",
            &format!(
                r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">{}</manifest:manifest>"#,
                entries.concat()
            ),
        ),
        part(
            "meta.xml",
            &format!(
                "<office:document-meta {names}><office:meta><dc:title>{title}</dc:title><meta:initial-creator>Erika Beispiel</meta:initial-creator><meta:keyword>invented</meta:keyword><meta:creation-date>2013-12-23T10:15:00Z</meta:creation-date><dc:date>2014-01-07T08:30:00Z</dc:date></office:meta></office:document-meta>"
            ),
        ),
        part(
            "styles.xml",
            &format!(
                "<office:document-styles {names}><office:styles>{styles}</office:styles>{masters}</office:document-styles>"
            ),
        ),
        part(
            "content.xml",
            &format!(
                "<office:document-content {names}><office:automatic-styles>{own}</office:automatic-styles><office:body>{body}</office:body></office:document-content>"
            ),
        ),
        ("Pictures/image1.png".into(), picture()),
    ]
}

/// An OpenDocument letter with a single picture anchored in the text.
pub fn illustrated_letter() -> Parts {
    let body = r#"<office:text><text:p>Headingword</text:p><text:p>
        <draw:frame draw:name="Postcard" text:anchor-type="as-char" svg:width="3cm" svg:height="2cm">
        <draw:image xlink:href="Pictures/image1.png" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>
        </draw:frame></text:p></office:text>"#;
    file("text", "Letter", "", "", "", body)
}

/// A place in centimeters: the left and the upper side, the width, the height.
fn place([x, y, wide, high]: [f32; 4]) -> String {
    format!(r#"svg:x="{x}cm" svg:y="{y}cm" svg:width="{wide}cm" svg:height="{high}cm""#)
}

fn page_format(name: &str, wide: f32, high: f32) -> String {
    format!(
        r#"<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{wide}cm" fo:page-height="{high}cm"/></style:page-layout>"#
    )
}

const LETTERS: &str =
    r##"<style:text-properties fo:font-family="Arial" fo:font-size="18pt" fo:color="#000000"/>"##;

/// A talk with two slides that are shown and one that is not. It is the same
/// one as [`office::pptx`](crate::office::pptx), with a few more constructs.
#[must_use]
pub fn odp() -> OfficeDocument {
    let frame = |class: &str, area: [f32; 4], content: &str| {
        let class = match class {
            "" => String::new(),
            class => format!(r#"presentation:class="{class}""#),
        };
        format!(
            r#"<draw:frame draw:style-name="box" {class} {}>{content}</draw:frame>"#,
            place(area)
        )
    };
    let text = |text: &str| format!("<draw:text-box><text:p>{text}</text:p></draw:text-box>");
    let title = |words: &str| frame("title", [1.7, 1.0, 19.5, 2.5], &text(words));
    let cell = |text: &str| format!("<table:table-cell><text:p>{text}</text:p></table:table-cell>");
    let table = format!(
        r#"<table:table><table:table-column table:style-name="column" table:number-columns-repeated="2"/><table:table-row table:style-name="row">{}{}</table:table-row></table:table>"#,
        cell("Cellone"),
        cell("Celltwo")
    );
    let list = "<draw:text-box><text:list><text:list-item><text:p>Listword</text:p><text:list><text:list-item><text:p>Innerword</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box>";
    let shape = format!(
        r#"<draw:custom-shape draw:style-name="shape" {}><text:p>Shapeword</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="hexagon" draw:modifiers="2700" draw:text-areas="?f1 0 ?f2 21600" draw:enhanced-path="M ?f1 0 L ?f2 0 21600 10800 ?f2 21600 ?f1 21600 0 10800 Z N"><draw:equation draw:name="f1" draw:formula="$0"/><draw:equation draw:name="f2" draw:formula="right-?f1"/></draw:enhanced-geometry></draw:custom-shape>"#,
        place([18.0, 4.0, 6.0, 2.5])
    );
    let image = r#"<draw:image xlink:href="Pictures/image1.png" xlink:type="simple"/>"#;
    let notes = |words: &str| {
        let area = place([2.0, 14.0, 17.0, 12.0]);
        format!(
            r#"<presentation:notes><draw:page-thumbnail presentation:class="page"/><draw:frame presentation:class="notes" {area}>{}</draw:frame></presentation:notes>"#,
            text(words)
        )
    };
    let comment = "<office:annotation svg:x=\"1cm\" svg:y=\"1cm\"><dc:creator>Erika Beispiel</dc:creator><dc:date>2014-01-07T08:30:00</dc:date><text:p>Commentword</text:p></office:annotation>";
    let page = |name: &str, style: &str, content: &[String]| {
        format!(
            r#"<draw:page draw:name="{name}" draw:style-name="{style}" draw:master-page-name="Plain">{}</draw:page>"#,
            content.concat()
        )
    };
    let pages = [
        page(
            "One",
            "shown",
            &[
                title("Headingword"),
                frame("", [1.7, 4.0, 8.0, 1.5], &text("Boxword")),
                frame("outline", [10.0, 4.0, 7.5, 3.0], list),
                shape,
                frame("", [1.7, 7.5, 16.0, 1.5], &table),
                frame("", [1.7, 11.0, 2.5, 2.5], image),
                comment.to_owned(),
                notes("Noteword"),
            ],
        ),
        page(
            "Two",
            "shown",
            &[
                title("Secondslide"),
                frame("", [1.7, 4.0, 20.0, 3.0], &text(&LANGUAGES.join(" "))),
            ],
        ),
        page("Three", "hidden", &[title("Hiddenslide")]),
    ];
    let own = format!(
        r##"<style:style style:name="shown" style:family="drawing-page"/><style:style style:name="hidden" style:family="drawing-page"><style:drawing-page-properties presentation:visibility="hidden"/></style:style><style:style style:name="column" style:family="table-column"><style:table-column-properties style:column-width="8cm"/></style:style><style:style style:name="row" style:family="table-row"><style:table-row-properties style:row-height="1.5cm"/></style:style><style:style style:name="box" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none"/>{LETTERS}</style:style><style:style style:name="shape" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#204080" draw:fill="solid" draw:fill-color="#e0e8ff" draw:textarea-vertical-align="middle"/>{LETTERS}</style:style>"##
    );
    let footer = frame("", [8.0, 12.0, 10.0, 1.5], &text("Masterword"));
    let masters = format!(
        r#"<office:automatic-styles>{}<style:style style:name="box" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none"/>{LETTERS}</style:style></office:automatic-styles><office:master-styles><style:master-page style:name="Plain" style:page-layout-name="screen">{footer}</style:master-page></office:master-styles>"#,
        page_format("screen", 25.4, 14.288)
    );
    let mut shown = vec![
        "Headingword",
        "Boxword",
        "Cellone",
        "Celltwo",
        "Listword",
        "Innerword",
        "Shapeword",
        "Secondslide",
        "Masterword",
    ];
    shown.extend(LANGUAGES);
    let body = format!(
        "<office:presentation>{}</office:presentation>",
        pages.concat()
    );
    OfficeDocument {
        parts: file("presentation", "Synthetic talk", "", &masters, &own, &body),
        shown,
        hidden: vec!["Noteword", "Commentword", "Hiddenslide"],
    }
}

/// A table with two sheets that are shown and one that is not, and a comment. It
/// is the same one as [`office::xlsx`](crate::office::xlsx), with a picture and a
/// box on the first sheet.
#[must_use]
pub fn ods() -> OfficeDocument {
    let text = |more: &str, word: &str| {
        format!(
            r#"<table:table-cell office:value-type="string">{more}<text:p>{word}</text:p></table:table-cell>"#
        )
    };
    let row = |cells: &[String]| {
        format!(
            r#"<table:table-row table:style-name="row">{}</table:table-row>"#,
            cells.concat()
        )
    };
    let comment = "<office:annotation><dc:creator>Max Muster</dc:creator><dc:date>2014-01-07T08:30:00</dc:date><text:p>Commentword</text:p></office:annotation>";
    let date = r#"<table:table-cell table:style-name="day" office:value-type="date" office:date-value="2013-12-23"><text:p>2013-12-23</text:p></table:table-cell>"#;
    // The result in the file is the one that its author saw.
    let result = r#"<table:table-cell table:formula="of:=1+1" office:value-type="float" office:value="4711"><text:p>4711</text:p></table:table-cell>"#;
    let languages = LANGUAGES.map(|word| row(&[text("", word)]));
    let rows = [
        row(&[text("", "Headingword"), text(comment, "Amountword")]),
        row(&[text("", "Dateword"), date.to_owned()]),
        row(&[text("", "Resultword"), result.to_owned()]),
        languages.concat(),
        // LibreOffice writes the rest of the sheet in this way.
        r#"<table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>"#.to_owned(),
    ];
    let shapes = format!(
        r#"<table:shapes><draw:frame draw:style-name="box" {}><draw:image xlink:href="Pictures/image1.png" xlink:type="simple"/></draw:frame><draw:custom-shape draw:style-name="box" {}><text:p>Boxword</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N"/></draw:custom-shape></table:shapes>"#,
        place([10.0, 1.0, 2.5, 2.5]),
        place([10.0, 4.5, 5.0, 1.5]),
    );
    let sheet = |name: &str, style: &str, shapes: &str, rows: &str| {
        format!(
            r#"<table:table table:name="{name}" table:style-name="{style}">{shapes}<table:table-column table:style-name="column" table:number-columns-repeated="3"/>{rows}</table:table>"#
        )
    };
    let sheets = [
        sheet("First", "shown", &shapes, &rows.concat()),
        sheet("Second", "shown", "", &row(&[text("", "Secondsheet")])),
        sheet("Third", "hidden", "", &row(&[text("", "Hiddensheet")])),
    ];
    let own = r##"<number:date-style style:name="iso"><number:year number:style="long"/><number:text>-</number:text><number:month number:style="long"/><number:text>-</number:text><number:day number:style="long"/></number:date-style><style:style style:name="shown" style:family="table" style:master-page-name="Paper"/><style:style style:name="hidden" style:family="table" style:master-page-name="Paper"><style:table-properties table:display="false"/></style:style><style:style style:name="column" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style><style:style style:name="row" style:family="table-row"><style:table-row-properties style:row-height="0.6cm"/></style:style><style:style style:name="day" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="iso"/><style:style style:name="box" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#204080" draw:fill="none"/></style:style>"##;
    let usual = r#"<style:style style:name="Default" style:family="table-cell"><style:text-properties style:font-name="Arial" fo:font-family="Arial" fo:font-size="11pt"/></style:style>"#;
    let band = |name: &str, side: &str| {
        format!(
            r#"<style:{name}-style><style:header-footer-properties fo:min-height="0.8cm" fo:margin-{side}="0.3cm"/></style:{name}-style>"#
        )
    };
    let masters = format!(
        r#"<office:automatic-styles><style:page-layout style:name="a4"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2cm"/>{}{}</style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Paper" style:page-layout-name="a4"><style:header><text:p>Headerword</text:p></style:header><style:footer><text:p>Footerword</text:p></style:footer></style:master-page></office:master-styles>"#,
        band("header", "bottom"),
        band("footer", "top"),
    );
    let mut shown = vec![
        "Headingword",
        "Amountword",
        "Dateword",
        "2013-12-23",
        "Resultword",
        "4711",
        "Boxword",
        "Secondsheet",
        "Headerword",
        "Footerword",
    ];
    shown.extend(LANGUAGES);
    let body = format!(
        "<office:spreadsheet>{}</office:spreadsheet>",
        sheets.concat()
    );
    OfficeDocument {
        parts: file(
            "spreadsheet",
            "Synthetic table",
            usual,
            &masters,
            own,
            &body,
        ),
        shown,
        hidden: vec!["Hiddensheet", "Commentword", "Muster"],
    }
}

/// A drawing with three pages. The last one has another size.
#[must_use]
pub fn odg() -> OfficeDocument {
    let object = |name: &str, more: &str, area: [f32; 4], word: &str| {
        format!(
            r#"<draw:{name} draw:style-name="line" {} {more}><text:p>{word}</text:p></draw:{name}>"#,
            place(area)
        )
    };
    let polygon = r#"svg:viewBox="0 0 6000 3000" draw:points="0,3000 3000,0 6000,3000""#;
    let curve = r#"svg:viewBox="0 0 6000 3000" svg:d="M0 1500c1000-3000 2000-3000 3000 0s2000 3000 3000 0z""#;
    let turned = r#"draw:transform="rotate (1.570796) translate (24cm 9cm)""#;
    let first = [
        object("rect", "", [2.0, 3.0, 6.0, 2.5], "Rectword"),
        object("ellipse", "", [10.0, 3.0, 6.0, 2.5], "Ellipseword"),
        object("polygon", polygon, [2.0, 7.0, 6.0, 3.0], "Polygonword"),
        object("path", curve, [10.0, 7.0, 6.0, 3.0], "Pathword"),
        r#"<draw:line draw:style-name="line" svg:x1="2cm" svg:y1="12cm" svg:x2="8cm" svg:y2="12cm"><text:p>Lineword</text:p></draw:line>"#.to_owned(),
        r#"<draw:connector draw:style-name="line" svg:x1="10cm" svg:y1="11cm" svg:x2="16cm" svg:y2="14cm"><text:p>Connectorword</text:p></draw:connector>"#.to_owned(),
        format!(
            r#"<draw:rect draw:style-name="line" svg:width="5cm" svg:height="1.5cm" {turned}><text:p>Turnedword</text:p></draw:rect>"#
        ),
    ];
    let second = [
        format!(
            "<draw:g>{}<draw:g>{}</draw:g></draw:g>",
            object("rect", "", [2.0, 3.0, 6.0, 2.5], "Groupword"),
            object("rect", "", [10.0, 3.0, 6.0, 2.5], "Deepword"),
        ),
        format!(
            r#"<draw:frame draw:style-name="line" {}><draw:image xlink:href="Pictures/image1.png" xlink:type="simple"/></draw:frame>"#,
            place([2.0, 7.0, 3.0, 3.0])
        ),
        format!(
            r#"<draw:frame draw:style-name="line" {}><draw:text-box><text:p>Boxword</text:p></draw:text-box></draw:frame>"#,
            place([10.0, 7.0, 6.0, 2.0])
        ),
        object(
            "rect",
            r#"draw:layer="unseen""#,
            [2.0, 12.0, 6.0, 2.0],
            "Layerword",
        ),
    ];
    let field = "<loext:page-name>&lt;page-name&gt;</loext:page-name>";
    let third = [
        object("rect", "", [2.0, 3.0, 6.0, 2.5], "Lastword"),
        object("rect", "", [2.0, 7.0, 6.0, 2.5], field),
    ];
    let page = |name: &str, master: &str, content: &[String]| {
        format!(
            r#"<draw:page draw:name="{name}" draw:master-page-name="{master}">{}</draw:page>"#,
            content.concat()
        )
    };
    let pages = [
        page("One", "Large", &first),
        page("Two", "Large", &second),
        // LibreOffice writes this name for a page without one.
        page("page3", "Small", &third),
    ];
    let style = format!(
        r##"<style:style style:name="line" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#204080" draw:fill="solid" draw:fill-color="#e0e8ff"/>{LETTERS}</style:style>"##
    );
    let master = |name: &str, format: &str, word: &str| {
        let word = object("rect", "", [2.0, 0.5, 5.0, 1.5], word);
        format!(
            r#"<style:master-page style:name="{name}" style:page-layout-name="{format}">{word}</style:master-page>"#
        )
    };
    let masters = format!(
        r#"<office:automatic-styles>{}{}{style}</office:automatic-styles><office:master-styles><draw:layer-set><draw:layer draw:name="layout"/><draw:layer draw:name="unseen" draw:display="none"/></draw:layer-set>{}{}</office:master-styles>"#,
        page_format("a4", 29.7, 21.0),
        page_format("a5", 14.8, 21.0),
        master("Large", "a4", "Masterword"),
        master("Small", "a5", "Smallmaster"),
    );
    let body = format!("<office:drawing>{}</office:drawing>", pages.concat());
    OfficeDocument {
        parts: file("graphics", "Synthetic drawing", "", &masters, &style, &body),
        shown: vec![
            "Rectword",
            "Ellipseword",
            "Polygonword",
            "Pathword",
            "Lineword",
            "Connectorword",
            "Turnedword",
            "Groupword",
            "Deepword",
            "Boxword",
            "Lastword",
            "Masterword",
            "Smallmaster",
        ],
        hidden: vec!["Layerword"],
    }
}
