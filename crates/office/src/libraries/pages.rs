//! OpenDocument presentations and drawings.

use std::path::Path;

use deckcraft_model::Presentation;
use deckcraft_pdf::PdfOptions;
use depaper_odf_pages::{Files, Lost, pages};
use quick_xml::Reader;
use quick_xml::events::Event;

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
    if manifest.is_some_and(|manifest| needs_password(&String::from_utf8_lossy(&manifest))) {
        return Err(Error::Password);
    }
    if package.read("content.xml", MOST_BYTES).is_none() {
        return Err(Error::Unreadable(match package.size("content.xml") {
            None => Damage::MissingPart,
            Some(size) if size > MOST_BYTES => Damage::TooLarge,
            Some(_) => Damage::Part,
        }));
    }
    Ok(Parts(package))
}

/// Whether the manifest names an encrypted part. The macros of an open file can
/// have a password of their own, and nobody here reads them.
fn needs_password(manifest: &str) -> bool {
    let mut reader = Reader::from_str(manifest);
    let mut is_macro = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                match element.local_name().as_ref() {
                    "file-entry" => {
                        let mut attributes = element.attributes().flatten();
                        let path =
                            attributes.find(|it| it.key.local_name().as_ref() == "full-path");
                        is_macro = path.is_some_and(|path| {
                            path.value.starts_with("Basic/") || path.value.starts_with("Dialogs/")
                        });
                    }
                    "encryption-data" if !is_macro => return true,
                    _ => {}
                }
            }
            Ok(Event::Eof) => return false,
            Ok(_) => {}
            Err(_) => return manifest.contains("encryption-data"),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_for_the_macros_alone_does_not_close_the_file() {
        let entry = |path: &str| {
            format!(
                r#"<m:file-entry m:full-path="{path}"><m:encryption-data m:checksum="x"><m:algorithm/></m:encryption-data></m:file-entry>"#
            )
        };
        let open = r#"<m:file-entry m:full-path="content.xml"/>"#;
        let manifest = |entries: &str| format!("<m:manifest>{entries}</m:manifest>");
        let programs = entry("Basic/Library/Module1.xml") + &entry("Dialogs/Library/Dialog1.xml");
        assert!(!needs_password(&manifest(open)));
        assert!(!needs_password(&manifest(&(programs.clone() + open))));
        assert!(needs_password(&manifest(
            &(programs + &entry("content.xml"))
        )));
        assert!(needs_password(&manifest(&entry("encrypted-package"))));
        assert!(needs_password(&(entry("Basic/Module1.xml") + "</x>")));
    }
}
