//! OpenDocument tables.

use std::path::Path;

use depaper_odf_sheets::{Lost, layouts, read};

use super::{pages, sheet};
use crate::{Converted, Damage, Error, Missing, Names, Result};

pub fn convert(file: &Path) -> Result<Converted> {
    let mut parts = pages::open(file)?;
    let mut read = read(&mut parts).ok_or(Error::Unreadable(Damage::OtherFormat))?;
    drop(parts);
    let pages = layouts(&mut read.workbook, &read.prints);
    sheet::draw(&read.workbook, &pages, &read.texts, lost(read.lost))
}

fn lost(lost: Lost) -> Vec<Missing> {
    let Lost {
        pictures,
        charts,
        shapes,
        objects,
        formulas,
        cells,
        has_controls,
        has_rules,
        has_header_pictures,
        has_changes,
        is_cut,
    } = lost;
    let mut missing = Vec::new();
    if !pictures.is_empty() {
        missing.push(Missing::Pictures(Names {
            count: pictures.len() as u64,
            names: pictures,
        }));
    }
    let mut add = |count, part: fn(u64) -> Missing| {
        if count > 0 {
            missing.push(part(count));
        }
    };
    add(charts, |count| Missing::Charts { count });
    add(shapes, |count| Missing::Shapes { count });
    add(objects, |count| Missing::Objects { count });
    add(formulas, |count| Missing::Formulas { count });
    add(cells, |count| Missing::Cells { count });
    for (is_there, part) in [
        (has_controls, Missing::Controls),
        (has_rules, Missing::Rules),
        (has_header_pictures, Missing::HeaderPictures),
        (has_changes, Missing::DeletedText),
        (is_cut, Missing::Other),
    ] {
        if is_there {
            missing.push(part);
        }
    }
    missing
}
