//! Tables of OpenDocument: what must not be lost, and files that somebody made to
//! hurt the server.

#[cfg(target_os = "linux")]
use std::path::Path;

use depaper_processing::Missing;
use depaper_test_documents::office::{OfficeDocument, pack};
use depaper_test_documents::open;

use crate::common::*;
#[cfg(target_os = "linux")]
use crate::office::Trap;
use crate::office::{
    WRITTEN, assert_archive_has, assert_properties, convert, lost, missing_fonts, office, pictures,
    unseen,
};

pub const ODS: &str = "application/vnd.oasis.opendocument.spreadsheet";
const CONTENT: &str = "content.xml";
const SECOND: &str = "<text:p>Secondsheet</text:p>";

/// The invented table with something else in the place of a text.
fn with(old: &str, new: &str) -> OfficeDocument {
    let mut table = open::ods();
    let (_, content) = table
        .parts
        .iter_mut()
        .find(|(name, _)| name == CONTENT)
        .unwrap();
    let text = std::str::from_utf8(content).unwrap();
    assert_eq!(text.matches(old).count(), 1, "{old}");
    *content = text.replace(old, new).into_bytes();
    table
}

#[test]
fn a_table_of_opendocument_loses_nothing_and_keeps_its_stored_results() {
    let table = open::ods();
    let folder = folder("open-table");
    let office = convert(&folder, "table.ods", ODS, &table);
    let all = [table.shown.clone(), table.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let only_in_text = [Missing::CommentsOnlyInText, Missing::HiddenSheetsOnlyInText];
    assert_eq!(office.missing, only_in_text);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("table.ods"), ODS, "Synthetic table");
    let seen = see(&office.pdf);
    // As many as the same table has in the format of Excel.
    assert_eq!(seen.pages.len(), 2);
    for page in &seen.pages {
        let size = [page.width, page.height].map(f64::round);
        assert_eq!(size, [595.0, 842.0]);
        for word in ["Headerword", "Footerword"] {
            assert!(page.words.iter().any(|found| found.text == word), "{word}");
        }
    }
    assert_eq!(lost(&table.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_eq!(pictures(&office.pdf), 1);
    assert_archive_has(&office, &table.shown, 2);
}

#[test]
fn what_a_table_loses_has_a_line() {
    let folder = folder("open-table-lost");
    let is_there = |name: &str, table: &OfficeDocument, part: &Missing| {
        let office = office(&folder, name, ODS, &pack(&table.parts));
        assert!(
            office.missing.contains(part),
            "{name}: {:?}",
            office.missing
        );
        office
    };
    let cell =
        r#"</table:table-cell><table:table-cell table:formula="of:=NOW()"/><table:table-cell>"#;
    let table = with(SECOND, &format!("{SECOND}{cell}"));
    is_there("formula.ods", &table, &Missing::Formulas { count: 1 });

    let changes = "<table:tracked-changes><table:cell-content-change><table:previous><table:change-track-table-cell><text:p>Oldword</text:p></table:change-track-table-cell></table:previous></table:cell-content-change></table:tracked-changes>";
    let table = with(
        "<office:spreadsheet>",
        &format!("<office:spreadsheet>{changes}"),
    );
    let office = is_there("changes.ods", &table, &Missing::DeletedText);
    assert!(!office.text.contains("Oldword"));

    let object = r#"<draw:frame svg:width="4cm" svg:height="2cm"><draw:object xlink:href="./Nowhere"/></draw:frame>"#;
    let table = with(SECOND, &format!("{object}{SECOND}"));
    is_there("object.ods", &table, &Missing::Objects { count: 1 });
}

/// Tables that name something outside of the file.
#[cfg(target_os = "linux")]
pub fn lures(secret: &Path) -> Vec<Trap> {
    let secret = format!("file://{}", secret.display());
    let server = "http://127.0.0.1:9/table.ods";
    let before_the_word = |part: String| pack(&with(SECOND, &format!("{part}{SECOND}")).parts);
    let picture = |link: &str| {
        let size = r#"svg:width="4cm" svg:height="2cm""#;
        before_the_word(format!(
            r#"<draw:frame {size}><draw:image xlink:href="{link}"/></draw:frame>"#
        ))
    };
    let source = |link: &str| {
        before_the_word(format!(
            r#"<table:cell-range-source table:name="A1" xlink:type="simple" xlink:href="{link}"/>"#
        ))
    };
    let formula = |formula: &str| {
        before_the_word(format!(
            r#"</table:table-cell><table:table-cell table:formula="of:={formula}"/><table:table-cell>"#
        ))
    };
    vec![
        ("table-picture-of-the-system", ODS, picture(&secret)),
        ("table-picture-of-the-network", ODS, picture(server)),
        ("table-source-of-the-system", ODS, source(&secret)),
        ("table-source-of-the-network", ODS, source(server)),
        (
            "table-formula-of-the-system",
            ODS,
            formula(&format!("'{secret}'#$Sheet1.A1")),
        ),
        (
            "table-formula-of-the-network",
            ODS,
            formula("WEBSERVICE(&quot;http://127.0.0.1:9/&quot;)"),
        ),
    ]
}

/// One element of a few bytes can stand for all cells of a sheet.
#[test]
fn a_table_with_all_cells_of_the_sheet_ends() {
    let folder = folder("open-table-large");
    let word = r#"office:value-type="string""#;
    let full = format!(
        r#"{SECOND}</table:table-cell></table:table-row><table:table-row table:number-rows-repeated="1000000"><table:table-cell {word} table:number-columns-repeated="16384"><text:p>Again</text:p>"#
    );
    let file = folder.join("full.ods");
    std::fs::write(&file, pack(&with(SECOND, &full).parts)).unwrap();
    let result = PROCESSING.office(&file, ODS, &depaper_processing::Stop::default());
    match result {
        Ok(office) => {
            let is_cells = |part: &Missing| matches!(part, Missing::Cells { .. });
            assert!(office.missing.iter().any(is_cells), "{:?}", office.missing);
        }
        Err(error) => assert!(
            crate::hostile::is_expected(&error),
            "the reason must be clear: {error}"
        ),
    }
    // The next call works.
    convert(&folder, "table.ods", ODS, &open::ods());
}
