//! Only the drawing process opens the original. Each subsequent process
//! sees a read-only plane of gray pixels and has its own time limit.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use image::GrayImage;
use image::codecs::jpeg::JpegEncoder;

use super::context::Context;
use super::document::{self, Document, Needs};
use super::picture::Pixels;
use super::picture_file::{PictureFile, Rules};
use super::tesseract::Scanned;
use super::viewer::Viewer;
use super::{Answer, GRAY, unsupported};
use crate::error::{Error, FileError, Result};
use crate::{Source, ZoneReader};

fn index(page: i32, count: usize) -> Result<usize> {
    let number = if page == -1 {
        count
    } else {
        usize::try_from(page).unwrap_or(0)
    };
    if number == 0 || number > count {
        return Err(FileError::NoSuchPage { page: number }.into());
    }
    Ok(number - 1)
}

fn pdf(
    context: &Context<'_>,
    input: &Path,
    page: i32,
    dpi: f32,
) -> Result<super::picture::Picture> {
    let programs = context.programs;
    let viewer = Viewer::load(&programs.pdfium, &programs.fonts)?;
    document::read(context, Needs::OnePage, |way| {
        let file = Document::open(&viewer, context, input, way)?;
        let page = index(page, file.shown.page_count())?;
        file.shown.render(page, dpi, 0, true)
    })
}

pub fn preview(context: &Context<'_>, input: &Path, page: i32) -> Result<Answer> {
    let image = pdf(context, input, page, 150.0)?.rgb();
    let file = File::create(context.file(super::FORM_PAGE))?;
    let mut buffer = std::io::BufWriter::new(file);
    let encoder = JpegEncoder::new_with_quality(&mut buffer, 90);
    image
        .write_with_encoder(encoder)
        .map_err(|error| Error::answer("the JPEG writer", error))?;
    std::io::Write::flush(&mut buffer)?;
    Ok(Answer::Picture(image.width(), image.height()))
}

pub fn draw(
    context: &Context<'_>,
    input: &Path,
    source: Source,
    page: i32,
    pixels: Option<u64>,
) -> Result<Answer> {
    let picture = match source {
        Source::Pdf => pdf(context, input, page, 300.0)?,
        Source::Picture => {
            let mut file = PictureFile::open(input)?;
            let rules = Rules {
                pixels,
                input_pixels: None,
                dpi: None,
                dpi_wins: false,
            };
            let page = index(page, file.frame_count(&rules))?;
            let frame = file.frame(page, &rules)?;
            if frame.is_damaged {
                return Err(Error::damaged("part of the frame is missing"));
            }
            frame.picture
        }
        Source::Text => return Err(unsupported("text/plain")),
    };
    let Pixels::Gray(gray) = picture.without_colors().pixels else {
        return Err(Error::answer("the page renderer", "expected a gray page"));
    };
    std::fs::write(context.file(GRAY), gray.as_raw())?;
    Ok(Answer::Picture(gray.width(), gray.height()))
}

pub fn read(
    context: &Context<'_>,
    input: &Path,
    (width, height): (u32, u32),
    [x, y, w, h]: [u32; 4],
    reader: ZoneReader,
) -> Result<Answer> {
    let mut file = File::open(input)?;
    if file.metadata()?.len() != u64::from(width) * u64::from(height)
        || w == 0
        || h == 0
        || w > width.saturating_sub(x)
        || h > height.saturating_sub(y)
    {
        return Err(Error::damaged("the zone does not fit its page"));
    }
    // Read just the rectangle, even for a small zone on a large scan.
    let mut part = GrayImage::new(w, h);
    for (row, line) in (y..y + h).zip(part.chunks_exact_mut(w as usize)) {
        let position = u64::from(row) * u64::from(width) + u64::from(x);
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(line)?;
    }
    let text = match reader {
        ZoneReader::Text(languages) => Scanned {
            context,
            languages: &languages.joined(),
            page: 0,
            dpi: 300.0,
        }
        .block(&part)?,
        ZoneReader::Barcode => {
            let input = context.file("zone.pgm");
            super::tesseract::write_gray(&part, &input)?;
            let program = &context.programs.zxing;
            let arguments = vec!["-single".into(), "-bytes".into(), input.into()];
            let result = context.run("ZXingReader", program, arguments, vec![], context.end)?;
            if result.code != 0 {
                return Err(Error::answer("ZXingReader", "could not read the zone"));
            }
            String::from_utf8(result.output).map_err(|error| Error::answer("ZXingReader", error))?
        }
    };
    Ok(Answer::Zone(text.trim().to_owned()))
}
