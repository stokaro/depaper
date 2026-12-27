//! Reads OpenDocument tables into the workbook of GridCraft.
//!
//! The reader is written from the OpenDocument standard, version 1.3. Where the
//! standard leaves a choice, a page looks as LibreOffice shows it.
//!
//! The file has the text of each cell as the program showed it. This text is on
//! the page, also if GridCraft would write the number in another way. The reader
//! calculates nothing, opens nothing outside of the file, and runs nothing in
//! it. What it cannot show is in [`Lost`].

mod address;
mod drawing;
mod edge;
mod empty;
mod heights;
mod looks;
mod lost;
mod paper;
mod results;
mod rules;
mod sheet;
mod stream;
mod values;

use std::sync::Arc;

use craft_odf::style::Styles;
use craft_xml::{El, Options};
use depaper_odf_pages::Files;
use gridcraft_model::{Sheet, Visibility, Workbook};

pub use self::lost::Lost;
pub use self::paper::{Pages, Print, layouts};
use self::sheet::Reader;
use self::stream::{End, Part};

/// A workbook, and what it cannot hold.
pub struct Read {
    pub workbook: Workbook,
    /// The paper and the printed ranges of each sheet.
    pub prints: Vec<Print>,
    /// Texts that no page shows, with the number of their sheet.
    pub texts: Vec<(usize, String)>,
    pub lost: Lost,
}

/// Why a file has no tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empty {
    /// The reader came to the end.
    NoTables,
    Damaged,
    /// The first table comes behind the limit.
    TooLarge,
    UnsupportedEncoding,
}

/// The tables of a file.
///
/// # Errors
///
/// There is no table before the end of the file, a mistake or a limit.
pub fn read(files: &mut dyn Files) -> Result<Read, Empty> {
    let content = files.read("content.xml").ok_or(Empty::Damaged)?;
    let common = files.read("styles.xml").and_then(|part| tree(&part).0);
    let styles = || Styles::read(common.as_ref(), None);
    let fill = |reader: &mut Reader<'_>| {
        stream::read(&content, |part| match part {
            Part::Styles(list) => reader.styles(&list),
            Part::Start(element) => reader.start(&element),
            Part::End(name) => reader.end(&name),
            Part::Whole(element) => reader.whole(&element),
        })
    };
    let mut reader = Reader::new(styles(), files);
    let mut end = fill(&mut reader);
    if reader.lacks_zeros() {
        drop(reader);
        reader = Reader::new(styles(), files).with_zeros();
        end = fill(&mut reader);
    }
    let empty = match end {
        End::Whole => Empty::NoTables,
        End::Damaged => Empty::Damaged,
        End::TooLarge => Empty::TooLarge,
        End::UnsupportedEncoding => return Err(Empty::UnsupportedEncoding),
    };
    let mut read = reader.finish(end == End::Whole).ok_or(empty)?;
    let workbook = &mut read.workbook;
    let is_visible = |sheet: &Arc<Sheet>| sheet.visibility == Visibility::Visible;
    if !workbook.sheets.iter().any(is_visible) {
        // This is a mistake of the program that wrote the file.
        for index in 0..workbook.sheets.len() {
            if let Some(sheet) = workbook.sheet_mut(index) {
                sheet.visibility = Visibility::Visible;
            }
        }
    }
    Ok(read)
}

/// A part with the usual names, up to its first mistake. False if there is one, or if
/// the end of the part is missing.
fn tree(content: &[u8]) -> (Option<El>, bool) {
    let names = craft_xml::Canonical::new(craft_odf::NAMESPACES);
    let read = |strict_end_tags: bool| {
        let options = Options {
            strict_end_tags,
            ..Options::canonical(&names)
        };
        options.parse_streaming_partial(content, &[], |_| Ok::<(), craft_xml::Error>(()))
    };
    match read(true) {
        (root, None) => (root, true),
        // A wrong end of an element is no reason to lose what follows.
        _ => (read(false).0, false),
    }
}
