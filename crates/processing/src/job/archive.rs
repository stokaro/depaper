//! Writes a new PDF: pages that are kept, pages that are pictures, the
//! invisible text, links, and everything that PDF/A asks for.

use std::path::Path;

use super::encode::Encoded;
use super::geometry::{Frame, Word};
use super::keep::KeptPage;
use super::layer::{LayerFont, free_name};
use super::links::{Bookmark, GoalWriter, Link};
use super::metadata::Metadata;
use super::profile;
use crate::error::Result;
use crate::pdf::{Data, Dictionary, Object, Stream, Writer, compressed, write_object};
use crate::settings::Output;

/// PDF/A allows sides from 3 to 14,400 points.
const SIDES: std::ops::RangeInclusive<f32> = 3.0..=14400.0;

pub struct Archive {
    pub target: Writer,
    output: Output,
    tree: u32,
    pages: Vec<u32>,
    /// How large a unit of the source is in the new file, for each page.
    scales: Vec<f32>,
    layer: LayerFont,
    layer_id: u32,
}

/// The parts of a page that do not depend on its content.
pub struct PageParts<'a> {
    pub index: usize,
    pub media: [f32; 4],
    /// The visible area with the final turn, in units of the new file.
    pub frame: Frame,
    /// Invisible, over the upright page.
    pub words: &'a [Word],
    pub links: &'a [Link],
}

/// What belongs to the whole document.
#[derive(Default)]
pub struct Whole {
    pub metadata: Metadata,
    pub bookmarks: Vec<Bookmark>,
    /// How a viewer shows the document: entries that Depaper made itself.
    pub view: Dictionary,
}

/// Whether PDF/A allows a page of this size.
pub fn allows_size(frame: &Frame) -> bool {
    has_allowed_sides(frame.area())
}

fn has_allowed_sides([left, bottom, right, top]: [f32; 4]) -> bool {
    SIDES.contains(&(right - left)) && SIDES.contains(&(top - bottom))
}

impl Archive {
    /// `scales` has an entry for each page.
    pub fn new(path: &Path, output: Output, scales: Vec<f32>) -> Result<Self> {
        let version = if output == Output::PdfA1 {
            "1.4"
        } else {
            "1.7"
        };
        let mut target = Writer::create(path, version)?;
        let tree = target.reserve();
        let layer_id = target.reserve();
        // A link can lead to a page that comes later.
        let pages = scales.iter().map(|_| target.reserve()).collect();
        Ok(Self {
            target,
            output,
            tree,
            pages,
            scales,
            layer: LayerFont::new(),
            layer_id,
        })
    }

    /// Adds a page of the source without a change of what it shows.
    pub fn add_kept(&mut self, page: KeptPage, parts: &PageParts<'_>) -> Result<()> {
        let mut content = b"q\n".to_vec();
        content.extend(page.content);
        content.extend(b"Q\n");
        self.page(content, page.resources, page.group, parts)
    }

    /// Adds a page that shows only a picture. `place` is the way from a square
    /// with sides of one to the page.
    pub fn add_picture(
        &mut self,
        picture: &Encoded,
        place: [f32; 6],
        parts: &PageParts<'_>,
    ) -> Result<()> {
        let image = add_image(&mut self.target, picture)?;
        let mut resources = Dictionary::new();
        resources
            .inner("XObject")
            .set("Page", Object::Reference(image));
        self.page(picture_content("Page", place), resources, None, parts)
    }

    fn page(
        &mut self,
        mut content: Vec<u8>,
        mut resources: Dictionary,
        group: Option<Dictionary>,
        parts: &PageParts<'_>,
    ) -> Result<()> {
        let frame = &parts.frame;
        let name = free_name(&resources);
        let text = self
            .layer
            .text(parts.words, frame.matrix(), frame.size().1, &name);
        if !text.is_empty() {
            content.extend(text);
            resources
                .inner("Font")
                .set(&name, Object::Reference(self.layer_id));
        }
        let content = self
            .target
            .add_stream(&compressed(Dictionary::new(), &content)?)?;
        // The invisible part of a sheet can be larger than PDF/A allows.
        let is_allowed = self.output == Output::Pdf || has_allowed_sides(parts.media);
        let media = if is_allowed {
            parts.media
        } else {
            frame.area()
        };
        let mut page = Dictionary::new()
            .with("Type", Object::name("Page"))
            .with("Parent", Object::Reference(self.tree))
            .with("MediaBox", rectangle(media))
            .with("Resources", resources)
            .with("Contents", Object::Reference(content));
        if frame.area() != media {
            page.set("CropBox", rectangle(frame.area()));
        }
        if frame.turn != 0 {
            page.set("Rotate", frame.turn);
        }
        if let Some(group) = group {
            page.set("Group", group);
        }
        let goals = GoalWriter {
            pages: &self.pages,
            scales: &self.scales,
        };
        let links = parts.links.iter().map(|link| goals.link(link, parts.index));
        let links: Vec<_> = links.collect();
        if !links.is_empty() {
            let links = links.into_iter().map(|link| self.target.add(link));
            let links = links.map(|id| id.map(Object::Reference));
            page.set("Annots", links.collect::<std::io::Result<Vec<_>>>()?);
        }
        self.target.write(self.pages[parts.index], &page.into())?;
        Ok(())
    }

    /// Writes what is left. All pages were added before.
    pub fn finish(mut self, whole: &Whole) -> Result<()> {
        let pages: Vec<_> = self.pages.iter().map(|id| Object::Reference(*id)).collect();
        let tree = Dictionary::new()
            .with("Type", Object::name("Pages"))
            .with("Count", pages.len() as i64)
            .with("Kids", pages);
        self.target.write(self.tree, &tree.into())?;
        if self.layer.is_used() {
            self.layer.write(&mut self.target, self.layer_id)?;
        } else {
            self.target.write(self.layer_id, &Object::Null)?;
        }
        // Readers without a PDF library look for the metadata as plain text.
        let metadata = Stream {
            dictionary: Dictionary::new()
                .with("Type", Object::name("Metadata"))
                .with("Subtype", Object::name("XML")),
            data: Data::Bytes(whole.metadata.xmp(self.output)),
        };
        let metadata = self.target.add_stream(&metadata)?;
        let mut catalog = whole
            .view
            .clone()
            .with("Type", Object::name("Catalog"))
            .with("Pages", Object::Reference(self.tree))
            .with("Metadata", Object::Reference(metadata));
        if self.output != Output::Pdf {
            let entries = Dictionary::new().with("N", 3);
            let profile = self
                .target
                .add_stream(&compressed(entries, profile::RGB)?)?;
            let intent = Dictionary::new()
                .with("Type", Object::name("OutputIntent"))
                .with("S", Object::name("GTS_PDFA1"))
                .with("OutputConditionIdentifier", Object::Text(b"sRGB".to_vec()))
                .with("Info", Object::Text(b"sRGB IEC61966-2.1".to_vec()))
                .with("DestOutputProfile", Object::Reference(profile));
            catalog.set("OutputIntents", vec![intent.into()]);
        }
        if let Some(language) = &whole.metadata.language {
            catalog.set("Lang", Object::Text(language.clone().into_bytes()));
        }
        if !whole.bookmarks.is_empty() {
            let goals = GoalWriter {
                pages: &self.pages,
                scales: &self.scales,
            };
            let bookmarks = goals.bookmarks(&whole.bookmarks, &mut self.target)?;
            catalog.set("Outlines", Object::Reference(bookmarks));
        }
        let catalog = self.target.add(catalog)?;
        let info = self.target.add(whole.metadata.info())?;
        let trailer = Dictionary::new()
            .with("Root", Object::Reference(catalog))
            .with("Info", Object::Reference(info));
        self.target.finish(trailer)?;
        Ok(())
    }
}

pub fn rectangle(area: [f32; 4]) -> Object {
    Object::Array(area.map(Object::from).to_vec())
}

/// Writes a picture with its profile, and returns its number.
pub fn add_image(target: &mut Writer, picture: &Encoded) -> Result<u32> {
    let mut image = picture.image.clone();
    if let Some(profile) = &picture.profile {
        let profile = Object::Reference(target.add_stream(profile)?);
        image
            .dictionary
            .set("ColorSpace", vec![Object::name("ICCBased"), profile]);
    }
    Ok(target.add_stream(&image)?)
}

pub fn picture_content(name: &str, place: [f32; 6]) -> Vec<u8> {
    let mut content = b"q\n".to_vec();
    for value in place {
        write_object(&mut content, &value.into());
        content.push(b' ');
    }
    content.extend(format!("cm\n/{name} Do\nQ\n").bytes());
    content
}
