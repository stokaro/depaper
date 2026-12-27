//! OpenDocument tables.

use std::path::Path;

use depaper_odf_sheets::{Empty, Lost, Pages, layouts, read};
use gridcraft_engine::cmd::print::MAX_PAGES;

use super::{pages, sheet};
use crate::{Converted, Damage, Error, Missing, Names, Result};

pub fn convert(file: &Path) -> Result<Converted> {
    let mut parts = pages::open(file)?;
    let mut read = read(&mut parts).map_err(|empty| {
        Error::Unreadable(match empty {
            Empty::NoTables => Damage::OtherFormat,
            Empty::Damaged => Damage::Part,
            Empty::TooLarge => Damage::TooLarge,
            Empty::UnsupportedEncoding => Damage::UnsupportedXmlEncoding,
        })
    })?;
    drop(parts);
    let Pages { layouts, is_cut } = layouts(&mut read.workbook, &read.prints);
    let mut missing = lost(read.lost);
    let most: usize = layouts.iter().map(|layout| layout.pages.len()).sum();
    // Behind the usual limit, all tables get their line in `draw`.
    if is_cut && most < MAX_PAGES {
        let most = most as u64;
        missing.push(Missing::LastPagesOnlyInText { most });
    }
    sheet::draw(&mut read.workbook, &layouts, &read.texts, missing)
}

fn lost(lost: Lost) -> Vec<Missing> {
    let Lost {
        pictures,
        charts,
        chart_cell_limit,
        sparklines,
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
    add(sparklines, |count| Missing::Charts { count });
    add(shapes, |count| Missing::Shapes { count });
    add(charts + objects, |count| Missing::Objects { count });
    add(formulas, |count| Missing::Formulas { count });
    add(cells, |count| Missing::Cells { count });
    for (is_there, part) in [
        (has_controls, Missing::Controls),
        (has_rules, Missing::Rules),
        (has_header_pictures, Missing::HeaderPictures),
        (has_changes, Missing::DeletedText),
        (chart_cell_limit, Missing::ChartCellLimit),
        (is_cut, Missing::Other),
    ] {
        if is_there {
            missing.push(part);
        }
    }
    missing
}
