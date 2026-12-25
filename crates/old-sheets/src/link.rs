//! Links of cells ([MS-XLS] 2.4.140 `HLink`, [MS-OSHARED] 2.3.7).

use crate::record::{Fields, wide_text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The first and the last cell, as row and column.
    pub first: (u16, u16),
    pub last: (u16, u16),
    /// The address of a page or a file. Nothing for a place in this file.
    pub address: Option<String>,
    pub place: Option<String>,
}

const ADDRESS: [u8; 16] = [
    0xe0, 0xc9, 0xea, 0x79, 0xf9, 0xba, 0xce, 0x11, 0x8c, 0x82, 0x00, 0xaa, 0x00, 0x4b, 0xa9, 0x0b,
];
const FILE: [u8; 16] = [0x03, 0x03, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

pub fn link(mut fields: Fields<'_>) -> Option<Link> {
    let [first_row, last_row, first_column, last_column] = fields.u16s()?;
    // The kind of the object, which is always a link, and its version.
    fields.take(16 + 4)?;
    let flags = fields.u32()?;
    let has = |bit: u32| flags & bit != 0;
    if has(0x10) {
        text(&mut fields)?;
    }
    if has(0x80) {
        text(&mut fields)?;
    }
    let address = match (has(0x01), has(0x0100)) {
        (true, true) => Some(text(&mut fields)?),
        (true, false) => Some(object(&mut fields)?),
        (false, _) => None,
    };
    let place = if has(0x08) {
        Some(text(&mut fields)?)
    } else {
        None
    };
    Some(Link {
        first: (first_row, first_column),
        last: (last_row, last_column),
        address,
        place,
    })
}

/// The number counts letters, with the zero at the end.
fn text(fields: &mut Fields<'_>) -> Option<String> {
    let length = usize::try_from(fields.u32()?).ok()?;
    fields.take(length.checked_mul(2)?).map(wide_text)
}

fn object(fields: &mut Fields<'_>) -> Option<String> {
    let kind = fields.take(16)?;
    if kind == ADDRESS {
        let length = usize::try_from(fields.u32()?).ok()?;
        return fields.take(length).map(wide_text);
    }
    if kind != FILE {
        return None;
    }
    let up = usize::from(fields.u16()?);
    let length = usize::try_from(fields.u32()?).ok()?;
    let narrow = fields.take(length)?.split(|byte| *byte == 0).next()?;
    // The version of the form, and room without a meaning.
    fields.take(4 + 20)?;
    let mut path = match fields.u32()? {
        0 => narrow.iter().map(|byte| char::from(*byte)).collect(),
        _ => {
            let length = usize::try_from(fields.u32()?).ok()?;
            fields.take(2)?;
            wide_text(fields.take(length)?)
        }
    };
    path.insert_str(0, &"..\\".repeat(up.min(100)));
    Some(path)
}
