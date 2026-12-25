//! The names of the sheets. Excel has rules for them, and not every program that
//! writes such a file knows the rules.

use std::collections::HashSet;

use craft_cfb::{CompoundFile, Version, write_streams};

use crate::record::{Fields, split};
use crate::sheet;

/// The record in the list of sheets ([MS-XLS] 2.4.28 `BoundSheet8`).
pub(crate) const HEAD: u16 = 0x0085;
const LONGEST: usize = 31;

/// The same names, with others in place of those that Excel does not allow.
pub(crate) fn allowed(names: &[&str]) -> Vec<String> {
    let mut used: HashSet<_> = names.iter().map(|name| name.to_lowercase()).collect();
    let mut seen = HashSet::new();
    let mut number = 0_usize;
    let name = |name: &&str| {
        if is_allowed(name) && seen.insert(name.to_lowercase()) {
            return (*name).to_owned();
        }
        loop {
            number += 1;
            let new = format!("Sheet{number}");
            if used.insert(new.to_lowercase()) {
                return new;
            }
        }
    };
    names.iter().map(name).collect()
}

fn is_allowed(name: &str) -> bool {
    let sign = |letter| matches!(letter, ':' | '\\' | '/' | '?' | '*' | '[' | ']');
    let length = name.chars().count();
    (1..=LONGEST).contains(&length)
        && !name.contains(sign)
        && !name.starts_with('\'')
        && !name.ends_with('\'')
        && !name.eq_ignore_ascii_case("History")
}

/// A file with the same sheets under the names from [`crate::Sheet::allowed_name`],
/// for a reader that refuses the others. It has nothing beside the sheets. Nothing
/// if all names are allowed, or if this crate cannot read the file.
#[must_use]
pub fn with_allowed_names(content: &[u8]) -> Option<Vec<u8>> {
    let file = CompoundFile::open(content).ok()?;
    let stream = file.read_path("Workbook").ok()?;
    let changed = changed(&stream)?;
    write_streams(Version::V3, &[("Workbook", &changed)]).ok()
}

/// The records before the first sheet get other lengths, so the places of all
/// sheets change too.
fn changed(stream: &[u8]) -> Option<Vec<u8>> {
    let mut heads = Vec::new();
    let mut left = stream;
    let globals = loop {
        let (kind, body, behind) = split(left)?;
        match kind {
            sheet::END => break stream.len() - behind.len(),
            // The names are not readable.
            0x002f => return None,
            HEAD => heads.push((stream.len() - left.len(), body)),
            _ => {}
        }
        left = behind;
    };
    let name = |body: &[u8]| {
        let mut fields = Fields(body);
        fields.take(6)?;
        fields.short_text()
    };
    let names: Option<Vec<_>> = heads.iter().map(|(_, body)| name(body)).collect();
    let names = names?;
    let allowed = allowed(&names.iter().map(String::as_str).collect::<Vec<_>>());
    if allowed == names {
        return None;
    }
    let mut new = Vec::with_capacity(stream.len());
    let mut places = Vec::new();
    let mut end = 0;
    for ((start, body), (name, allowed)) in heads.iter().zip(names.iter().zip(&allowed)) {
        new.extend(&stream[end..*start]);
        end = start + 4 + body.len();
        places.push(new.len() + 4);
        if name == allowed {
            new.extend(&stream[*start..end]);
            continue;
        }
        let letters = [&[allowed.len() as u8, 0], allowed.as_bytes()].concat();
        let length = (6 + letters.len()) as u16;
        new.extend([HEAD, length].map(u16::to_le_bytes).concat());
        new.extend(&body[..6]);
        new.extend(letters);
    }
    new.extend(&stream[end..globals]);
    let further = (new.len() as u32).wrapping_sub(globals as u32);
    for place in places {
        let number: &mut [u8; 4] = new.get_mut(place..)?.first_chunk_mut()?;
        *number = u32::from_le_bytes(*number)
            .wrapping_add(further)
            .to_le_bytes();
    }
    new.extend(&stream[globals..]);
    Some(new)
}
