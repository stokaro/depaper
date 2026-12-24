//! What text recognition finds on the picture of a page.

use image::GrayImage;

use super::borders::Reader;
use super::picture::{self, Picture, Pixels};
use super::tesseract::{Recognized, Scanned};
use crate::error::Result;
use crate::rules::Reading;
use crate::settings::{Clean, Settings};

pub struct Scan {
    /// The clockwise turn that makes the page upright.
    pub turn: i64,
    /// The clockwise tilt of the lines after that, if the page gets level.
    pub tilt: Option<f32>,
    pub recognized: Recognized,
}

impl Scan {
    pub fn read(
        picture: &Picture,
        paper: &Scanned<'_>,
        settings: &Settings,
        reading: Reading,
    ) -> Result<Self> {
        let mut picture = picture.for_recognition().without_colors();
        if settings.clean != Clean::None && settings.remove_borders {
            picture = picture.without_borders(Reader::Recognition);
        }
        let Picture {
            pixels: Pixels::Gray(gray),
            dpi,
        } = picture
        else {
            unreachable!("the picture for the recognition is gray");
        };
        if picture::is_empty(&gray) {
            return Ok(Self {
                turn: 0,
                tilt: None,
                recognized: Recognized::default(),
            });
        }
        let paper = Scanned { dpi, ..*paper };
        let picture = |image| Picture {
            pixels: Pixels::Gray(image),
            dpi,
        };
        let recognize = |image: &GrayImage| {
            if settings.clean == Clean::None || !settings.remove_dots {
                return paper.recognize(image);
            }
            match picture(image.clone()).without_dots().pixels {
                Pixels::Gray(image) => paper.recognize(&image),
                Pixels::Rgb(_) => paper.recognize(image),
            }
        };
        let gray_of = |changed: Picture| match changed.pixels {
            Pixels::Gray(image) => image,
            Pixels::Rgb(image) => image::imageops::grayscale(&image),
        };

        let (mut turn, mut upright, mut known) = (0, gray, None);
        if settings.rotate {
            let found = paper.orientation(&upright)?;
            let is_sure =
                |(turn, sure): &(i64, f64)| *turn != 0 && *sure >= settings.rotate_threshold;
            if let Some((wanted, _)) = found.filter(is_sure) {
                // Only words prove a turn. A pattern can look like letters
                // that stand on their head. Tesseract also reads lines that
                // stand on their side, so the number of words can be equal.
                let turned = gray_of(picture(upright.clone()).turned(wanted));
                let after = recognize(&turned)?;
                let before = recognize(&upright)?;
                if after.sure > 0 && after.sure * 10 >= before.sure * 9 {
                    (turn, upright, known) = (wanted, turned, Some(after));
                } else {
                    known = Some(before);
                }
            }
        }
        if let Some(tilt) = picture::tilt(&upright, dpi) {
            let level = picture(upright.clone()).leveled(tilt);
            let size = level.size_in_points();
            let recognized = recognize(&gray_of(level))?;
            // Only lines of text prove a tilt. A slanted drawing stays as it is.
            if recognized.has_paragraph() {
                // The other text of the page would not be level after that.
                let is_leveled = settings.deskew && reading != Reading::Redo;
                return Ok(Self {
                    turn,
                    tilt: is_leveled.then_some(tilt),
                    recognized: if is_leveled {
                        recognized
                    } else {
                        recognized.on_tilted_page(tilt, size)
                    },
                });
            }
        }
        let recognized = match known {
            Some(recognized) => recognized,
            None => recognize(&upright)?,
        };
        Ok(Self {
            turn,
            tilt: None,
            recognized,
        })
    }

    /// The reason why the page must be drawn again, if there is one. A turn by
    /// a quarter is only a mark on the page.
    pub fn redraw(&self, settings: &Settings, reading: Reading) -> Option<&'static str> {
        if reading == Reading::Force {
            Some("the settings ask for it")
        } else if self.tilt.is_some() {
            Some("it was not level")
        } else if cleans_page(settings, reading) {
            Some("it was cleaned")
        } else {
            None
        }
    }

    pub fn corrected(&self, picture: Picture, settings: &Settings, reading: Reading) -> Picture {
        let is_cleaned = cleans_page(settings, reading);
        let mut picture = picture.turned(self.turn);
        // This comes first, because the corners of a leveled page get the
        // colors of its edges.
        if is_cleaned && settings.remove_borders {
            picture = picture.without_borders(Reader::Person);
        }
        if let Some(tilt) = self.tilt {
            picture = picture.leveled(tilt);
        }
        if is_cleaned && settings.remove_dots {
            picture = picture.without_dots();
        }
        picture
    }
}

/// The page of the archive file shows the result of the cleaning.
pub fn cleans_page(settings: &Settings, reading: Reading) -> bool {
    let has_steps = settings.remove_dots || settings.remove_borders;
    settings.clean == Clean::Final && has_steps && reading != Reading::Redo
}
