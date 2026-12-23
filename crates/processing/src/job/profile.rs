//! Color profiles: which ones a PDF/A file can have.

use crate::pdf::Checked;
use crate::settings::Output;

/// What red, green and blue mean, and what cyan, magenta, yellow and black
/// mean in a file that does not say it.
pub const RGB: &[u8] = include_bytes!("../../profiles/sRGB-v2-micro.icc");
pub const CMYK: &[u8] = include_bytes!("../../profiles/CGATS001Compat-v2-micro.icc");

/// Profiles of printers have about 2 MB.
pub const LARGEST: usize = 32 << 20;

/// Checks the head of a profile: its version, class and color space.
pub fn check(data: &[u8], channels: i64, output: Output) -> Checked<()> {
    let head = data.get(..128).ok_or("a color profile is damaged")?;
    if !is_complete(data) {
        return Err("a color profile is damaged".into());
    }
    let newest = if output == Output::PdfA1 { 2 } else { 4 };
    let classes: [&[u8]; 4] = [b"scnr", b"mntr", b"prtr", b"spac"];
    let space: &[u8] = match channels {
        1 => b"GRAY",
        3 => b"RGB ",
        4 => b"CMYK",
        _ => return Err("a color profile is damaged".into()),
    };
    let is_allowed = &head[36..40] == b"acsp"
        && head[8] <= newest
        && classes.contains(&&head[12..16])
        && &head[16..20] == space;
    if is_allowed {
        Ok(())
    } else {
        Err("it has a color profile that PDF/A does not allow".into())
    }
}

fn is_complete(data: &[u8]) -> bool {
    let size = data
        .first_chunk()
        .map(|size| u32::from_be_bytes(*size) as usize);
    size.is_some_and(|size| size > 128 && size <= data.len())
}

/// Whether the profile describes pixels with this number of channels.
pub fn fits(data: &[u8], channels: u8) -> bool {
    let space: &[u8] = match channels {
        1 => b"GRAY",
        3 => b"RGB ",
        _ => b"CMYK",
    };
    is_complete(data) && data.get(16..20) == Some(space) && data.get(36..40) == Some(b"acsp")
}

/// The profile of a picture, if it says more than what PDF/A files of Depaper
/// have anyway.
pub fn needed(profile: Option<Vec<u8>>, channels: u8, notes: &mut Vec<String>) -> Option<Vec<u8>> {
    let profile = profile?;
    if !fits(&profile, channels) {
        notes
            .push("its color profile is damaged or belongs to other colors, and is ignored".into());
        return None;
    }
    let is_usual = channels == 3 && profile.windows(4).any(|name| name == b"sRGB");
    (!is_usual).then_some(profile)
}
