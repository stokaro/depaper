//! Read all labels in one bounded process, in page order.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Processing, unexpected};
use crate::error::Result;
use crate::job::{Answer, Task};
use crate::{Source, Stop};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarcodeSettings {
    pub store_values: bool,
    pub tiff: bool,
    /// Zero means all pages.
    pub max_pages: u32,
    pub dpi: u32,
    pub upscale: f64,
    pub pixels: Option<u64>,
    /// Hard limit for input picture frames before reading barcodes.
    pub input_pixels: Option<u64>,
}

impl Default for BarcodeSettings {
    fn default() -> Self {
        Self {
            store_values: false,
            tiff: false,
            max_pages: 0,
            dpi: 300,
            upscale: 0.0,
            pixels: None,
            input_pixels: Some(crate::settings::USUAL_PIXELS),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCode {
    /// Page numbers start at one.
    pub page: i32,
    pub value: String,
    pub format: String,
}

impl Processing {
    /// A failed page invalidates the whole reading. In particular a caller
    /// must never replace a previous reading with half of a new one.
    pub fn barcodes(
        &self,
        file: &Path,
        source: Source,
        settings: &BarcodeSettings,
        stop: &Stop,
    ) -> Result<Vec<PageCode>> {
        let _place = self.place(stop)?;
        let folder = self.folder()?;
        let task = Task::Barcodes {
            source,
            settings: *settings,
        };
        match self.work(file, folder.path(), task, 1, self.usual_end(), stop)? {
            Answer::Barcodes(codes) => Ok(codes),
            _ => Err(unexpected()),
        }
    }
}
