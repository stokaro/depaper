//! OpenDocument presentations and drawings.

use std::path::Path;

use deckcraft_model::Presentation;
use deckcraft_pdf::PdfOptions;
use depaper_odf_pages::{Files, Lost, pages};

use super::package::Package;
use super::{slides, unreadable};
use crate::{Converted, Damage, Error, Missing, Names, Result};

const MOST_BYTES: u64 = 256 << 20;
/// DeckCraft draws a page as two pictures. A sheet of the format A0 with the
/// usual resolution would need more memory than the process has.
const MOST_PIXELS: f64 = 16e6;

/// The parts of an OpenDocument file.
pub struct Parts(Package);

impl Files for Parts {
    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        self.0.read(name, MOST_BYTES)
    }
}

/// Opens a file that has something in it and needs no password.
pub fn open(file: &Path) -> Result<Parts> {
    let package = Package::open(file).ok_or(Error::Unreadable(Damage::Container))?;
    let manifest = package.read("META-INF/manifest.xml", MOST_BYTES);
    if manifest.is_some_and(|manifest| {
        let mark = b"encryption-data";
        manifest.windows(mark.len()).any(|part| part == mark)
    }) {
        return Err(Error::Password);
    }
    if package.read("content.xml", MOST_BYTES).is_none() {
        return Err(Error::Unreadable(Damage::MissingPart));
    }
    Ok(Parts(package))
}

pub fn convert(file: &Path) -> Result<Converted> {
    let pages = pages(&mut open(file)?).ok_or(Error::Unreadable(Damage::OtherFormat))?;
    if pages.parts.is_empty() {
        return Err(Error::Unreadable(Damage::NoPages));
    }
    let mut missing = lost(pages.lost);
    let (mut text, mut shown, mut pdfs) = (Vec::new(), Vec::new(), Vec::new());
    for part in &pages.parts {
        text.push(slides::text(part, false));
        shown.push(slides::text(part, true));
        missing.extend(slides::missing(part, &[], false));
        if part.slides.iter().any(|slide| !slide.hidden) {
            pdfs.push(deckcraft_pdf::export(part, &options(part)).map_err(unreadable)?);
        }
    }
    if pdfs.is_empty() {
        return Err(Error::Unreadable(Damage::NoPages));
    }
    Ok(Converted {
        text: text.join("\n\n"),
        shown: shown.join("\n\n"),
        source: None,
        pdfs,
        missing,
    })
}

fn options(part: &Presentation) -> PdfOptions {
    let usual = PdfOptions::default();
    let size = part.slide_size;
    let inches = (size.width / 72.0) * (size.height / 72.0);
    PdfOptions {
        dpi: usual.dpi.min((MOST_PIXELS / inches.max(1e-6)).sqrt()),
        ..usual
    }
}

fn lost(lost: Lost) -> Vec<Missing> {
    let Lost {
        pictures,
        objects,
        equations,
        fields,
        has_other_numbers,
        is_cut,
    } = lost;
    let mut missing = Vec::new();
    if !pictures.is_empty() {
        missing.push(Missing::Pictures(Names {
            count: pictures.len() as u64,
            names: pictures,
        }));
    }
    if objects > 0 {
        missing.push(Missing::Objects { count: objects });
    }
    if equations > 0 {
        missing.push(Missing::Equations { count: equations });
    }
    if fields > 0 {
        missing.push(Missing::Fields { count: fields });
    }
    if is_cut || has_other_numbers {
        missing.push(Missing::Other);
    }
    missing
}
