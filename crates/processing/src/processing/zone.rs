//! Draw each page once. Keep its pixels private between the drawing process
//! and the shorter processes for its individual zones.

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Processing, enter, unexpected};
use crate::error::Result;
use crate::folder::PrivateFolder;
use crate::job::{self, Answer, Task};
use crate::{Languages, Source, Stop};

/// A rectangle in the editor's coordinate system. Without a source size the
/// coordinates already refer to the rendered pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneArea {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub source_width: Option<u32>,
    pub source_height: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneReader {
    Text(Languages),
    Barcode,
}

#[derive(Debug)]
pub struct ZonePage<'a> {
    processing: &'a Processing,
    folder: PrivateFolder,
    size: (u32, u32),
}

impl Processing {
    fn zone_gate(&self, reader: &ZoneReader) -> &super::Gate {
        match reader {
            ZoneReader::Text(_) => &self.gate,
            ZoneReader::Barcode => &self.short_gate,
        }
    }

    /// One numbered page of a PDF for the form editor, at 150 dpi.
    pub fn form_page(&self, file: &Path, page: i32, stop: &Stop) -> Result<std::fs::File> {
        let _place = enter(&self.short_gate, 1, stop)?;
        let folder = self.folder()?;
        let end = Instant::now() + self.limits.time.min(Duration::from_secs(60));
        let answer = self.work(file, folder.path(), Task::FormPage(page), 1, end, stop)?;
        let Answer::Picture(..) = answer else {
            return Err(unexpected());
        };
        // Keep only the open handle. The private directory goes away now.
        Ok(std::fs::File::open(folder.path().join(job::FORM_PAGE))?)
    }

    /// Pages start at one. Use -1 for the last page, including multi-frame TIFF files.
    pub fn zone_page(
        &self,
        file: &Path,
        source: Source,
        page: i32,
        pixels: Option<u64>,
        stop: &Stop,
    ) -> Result<ZonePage<'_>> {
        let _place = enter(&self.short_gate, 1, stop)?;
        let folder = self.folder()?;
        let task = Task::ZonePage {
            source,
            page,
            pixels,
        };
        let end = Instant::now() + self.limits.time.min(Duration::from_secs(60));
        let answer = self.work(file, folder.path(), task, 1, end, stop)?;
        let Answer::Picture(width, height) = answer else {
            return Err(unexpected());
        };
        Ok(ZonePage {
            processing: self,
            folder,
            size: (width, height),
        })
    }
}

/// Scale both edges in a wider type before clipping them. A one-pixel
/// remainder cannot yield reliable text.
fn edges(start: u32, length: u32, source: Option<u32>, size: u32) -> Option<(u32, u32)> {
    let source = u64::from(source.unwrap_or(size));
    let scale = |x: u32| {
        let position = (u64::from(x) * u64::from(size)).checked_div(source)?;
        u32::try_from(position.min(u64::from(size))).ok()
    };
    let left = scale(start)?;
    let right = scale(start.saturating_add(length))?;
    (right - left >= 2).then_some((left, right - left))
}

impl ZonePage<'_> {
    /// A blank zone gives an empty string. A missing or unreadable part
    /// cannot safely be treated as blank when assembling a value.
    pub fn read(&self, area: ZoneArea, reader: ZoneReader, stop: &Stop) -> Result<Option<String>> {
        let (width, height) = self.size;
        let across = edges(area.x, area.width, area.source_width, width);
        let down = edges(area.y, area.height, area.source_height, height);
        let Some(((x, w), (y, h))) = across.zip(down) else {
            return Ok(None);
        };
        let _place = enter(self.processing.zone_gate(&reader), 1, stop)?;
        let folder = self.processing.folder()?;
        let file = self.folder.path().join(job::GRAY);
        let task = Task::Zone {
            size: self.size,
            area: [x, y, w, h],
            reader,
        };
        let end = Instant::now() + self.processing.limits.time.min(Duration::from_secs(30));
        let answer = self
            .processing
            .work(&file, folder.path(), task, 1, end, stop)?;
        let Answer::Zone(text) = answer else {
            return Err(unexpected());
        };
        Ok(Some(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_zones_wait_for_ocr_and_barcode_zones_can_still_work() {
        let processing = Processing::new(crate::Programs::find(), crate::Limits::default());
        let stop = Stop::new();
        let _busy = enter(&processing.gate, 1, &stop).unwrap();
        // A stopped wait returns immediately when all places are occupied.
        stop.stop();
        let text = ZoneReader::Text(Languages::default());
        assert!(enter(processing.zone_gate(&text), 1, &stop).is_err());
        assert!(enter(processing.zone_gate(&ZoneReader::Barcode), 1, &stop).is_ok());
    }

    #[test]
    fn scale_the_edges_before_clipping() {
        assert_eq!(edges(1, 3, Some(4), 10), Some((2, 8)));
        assert_eq!(edges(0, 3, Some(0), 10), None);
        assert_eq!(edges(9, u32::MAX, None, 10), None);
        assert_eq!(edges(8, u32::MAX, None, 10), Some((8, 2)));
        assert_eq!(edges(u32::MAX, u32::MAX, Some(1), 10), None);
    }
}
