//! Files with pictures: what they show, how large it is, and which way is up.
//!
//! The crate `uturis-picture` reads the files, except HEIC. This module has the rules of
//! Depaper: which files it takes, how a picture becomes a page, and what a person reads
//! about a damaged one. The parent of this process ends it when the time is over, so
//! nothing stops the crate here.

use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use image::imageops::interpolate_bilinear;
use image::{DynamicImage, GrayImage, ImageBuffer, Pixel, RgbImage};
use uturis_base::{Gap, Instead, LimitKind, Limits, NotShown, Stop};
use uturis_picture::{Channels, Direction, Format, Profile, Request};

use super::picture::{Picture, Pixels};
use super::{profile, too_little_memory};
use crate::error::{Error, FileError, Result};
use crate::processing::cannot_read;
use crate::settings::USUAL_PIXELS;

/// Width of an A4 page in inches.
const PAGE_WIDTH: f32 = 595.276 / 72.0;
/// A picture with more pixels does not fit into the memory of one process, also
/// if the settings have no limit.
pub const MOST_BYTES: u64 = 4 << 30;
const MOST_FRAMES: u32 = 10_000;

pub struct PictureFile {
    path: PathBuf,
    content: Content,
}

enum Content {
    /// `uturis-picture` does not read it.
    Heic(Vec<u8>),
    Other(uturis_picture::PictureFile<File>),
}

/// What the settings say about pictures.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// The most pixels, without a warning.
    pub pixels: Option<u64>,
    /// A separate hard limit on input dimensions, even with OCR off.
    pub input_pixels: Option<u64>,
    /// The resolution of a picture that does not say its own.
    pub dpi: Option<f32>,
    /// Whether `dpi` wins over the resolution in the file.
    pub dpi_wins: bool,
}

/// One picture of a file. It becomes one page.
pub struct Frame {
    /// Upright, with 8 bits for each channel, on white paper.
    pub picture: Picture,
    /// What the values of the pixels mean, if this is not sRGB.
    pub profile: Option<Vec<u8>>,
    /// The bytes of a JPEG file, which can go into a PDF without a loss.
    pub jpeg: Option<Jpeg>,
    /// What a person should know.
    pub notes: Vec<String>,
    /// The file is cut or damaged, so a part of the picture is missing or wrong.
    pub is_damaged: bool,
}

#[derive(Debug)]
pub struct Jpeg {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    /// The values of CMYK pictures from Adobe programs are turned around.
    pub is_inverted: bool,
    /// The way from the stored to the upright picture. Both have the corners
    /// (0, 0) at the bottom left and (1, 1) at the top right.
    pub upright: [f32; 6],
}

pub fn unreadable(error: impl std::fmt::Display) -> Error {
    let reason = crate::child::plain(&error.to_string());
    Error::damaged(format!("the picture cannot be read: {reason}"))
}

pub fn not_supported(reason: impl std::fmt::Display) -> Error {
    let reason = crate::child::plain(&reason.to_string());
    FileError::PictureNotSupported { reason }.into()
}

/// The crate tells a file with a mistake from one that it cannot read.
fn picture_error(error: uturis_base::Error) -> Error {
    use uturis_base::Error as Reason;
    match error {
        Reason::UnknownFormat => not_supported("its format is not known"),
        Reason::NotSupported { what } => not_supported(what),
        Reason::Damaged { what } => unreadable(what),
        Reason::EndMissing => unreadable("it ends too early"),
        Reason::Limit {
            kind: LimitKind::Frames,
            ..
        } => unreadable("the picture has too many frames"),
        // The rules have looked at the pixels before.
        Reason::Limit { .. } => too_little_memory(),
        Reason::NoSuchPage { index, .. } => {
            let page = index as usize + 1;
            FileError::NoSuchPage { page }.into()
        }
        Reason::Read(error) => cannot_read(&error),
        error => unreadable(error),
    }
}

#[cfg(feature = "heic")]
fn heic_error(error: craft_heif::Error) -> Error {
    use craft_heif::Error::{Limit, Malformed, Unsupported};
    match error {
        Unsupported(reason) => not_supported(reason),
        // A file above a limit is not damaged.
        Limit(reason) => not_supported(&reason),
        Malformed(reason) => unreadable(reason),
    }
}

impl PictureFile {
    pub fn open(path: &Path) -> Result<Self> {
        let failed = |error| cannot_read(&error);
        let mut file = File::open(path).map_err(failed)?;
        let mut head = Vec::new();
        let mut start = file.by_ref().take(Format::HEAD as u64);
        start.read_to_end(&mut head).map_err(failed)?;
        if head.is_empty() {
            return Err(FileError::Empty.into());
        }
        file.rewind().map_err(failed)?;
        let content = if head.get(4..8) == Some(b"ftyp") {
            let mut data = Vec::new();
            file.read_to_end(&mut data).map_err(failed)?;
            Content::Heic(data)
        } else {
            use Format::{Bmp, Gif, Jpeg, Png, Tiff, WebP};
            // The crate knows more, and Depaper takes no document in them.
            let (Bmp | Gif | Jpeg | Png | Tiff | WebP) =
                Format::detect(&head, None).ok_or_else(unknown_format)?
            else {
                return Err(unknown_format());
            };
            // The rules look at the pixels, because they give a warning first.
            let mut limits = Limits::none();
            limits.decoder_bytes = MOST_BYTES;
            limits.frames = MOST_FRAMES;
            let file = uturis_picture::PictureFile::open(file, None, &limits, &Stop::new());
            Content::Other(file.map_err(picture_error)?)
        };
        Ok(Self {
            path: path.to_owned(),
            content,
        })
    }

    /// The bytes of the file, for a copy of a JPEG.
    pub fn data(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.path).map_err(|error| cannot_read(&error))
    }

    /// Whether the picture already lost something when it was compressed.
    pub fn is_lossy(&self) -> bool {
        match &self.content {
            Content::Heic(_) => true,
            Content::Other(file) => matches!(file.format(), Format::Jpeg | Format::WebP),
        }
    }

    pub fn frame_count(&mut self, rules: &Rules) -> usize {
        let count = match &self.content {
            // The others are animations, and a page shows their first picture.
            Content::Other(file) if file.format() == Format::Tiff => file.frames() as usize,
            _ => 1,
        };
        // The end of the file can be missing in its last frame, or in front of it.
        if count > 1 && self.lacks_frames() {
            let last = self.frame(count - 1, rules);
            if matches!(last, Err(Error::File(FileError::Damaged { .. }))) {
                return count - 1;
            }
        }
        count
    }

    /// Whether the list of the frames is damaged, so that some can be missing.
    pub fn lacks_frames(&self) -> bool {
        match &self.content {
            Content::Other(file) => file.format() == Format::Tiff && file.frames_gap().is_some(),
            Content::Heic(_) => false,
        }
    }

    pub fn frame(&mut self, index: usize, rules: &Rules) -> Result<Frame> {
        match &mut self.content {
            Content::Heic(data) => heic(data, rules),
            Content::Other(file) => other(file, index, rules),
        }
    }
}

/// An import without OCR or an archive still needs the dimensions of
/// every input page. A thumbnail visits only the first one.
pub(super) fn check_dimensions(path: &Path, limit: u64) -> Result<()> {
    let rules = Rules {
        input_pixels: Some(limit),
        pixels: None,
        dpi: None,
        dpi_wins: false,
    };
    match PictureFile::open(path)?.content {
        Content::Other(mut file) => {
            let count = if file.format() == Format::Tiff {
                file.frames()
            } else {
                1
            };
            for index in 0..count {
                let info = file.info(index, &Stop::new()).map_err(picture_error)?;
                rules.check(info.width, info.height)?;
            }
        }
        #[cfg(feature = "heic")]
        Content::Heic(data) => {
            let head = craft_heif::probe(&data).map_err(heic_error)?;
            rules.check(head.width, head.height)?;
        }
        #[cfg(not(feature = "heic"))]
        Content::Heic(_) => {
            return Err(FileError::Unsupported {
                media_type: "image/heic".into(),
            }
            .into());
        }
    }
    Ok(())
}

fn unknown_format() -> Error {
    not_supported("its format is not known")
}

fn other(
    file: &mut uturis_picture::PictureFile<File>,
    index: usize,
    rules: &Rules,
) -> Result<Frame> {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    let info = file.info(index, &Stop::new()).map_err(picture_error)?;
    let mut notes = rules.check(info.width, info.height)?;
    let profile = match &info.profile {
        Some(Profile::Icc(data)) => Some(data.clone()),
        _ => None,
    };
    if info.channels == Channels::Cmyk
        && !profile
            .as_deref()
            .is_some_and(|data| profile::fits(data, 4))
    {
        return Err(FileError::ColorsNotKnown.into());
    }
    let request = Request::full().of_frame(index).with_gaps();
    let picture = file.decode(&request, &Stop::new()).map_err(picture_error)?;
    let is_damaged = add_gaps(&picture.not_shown, info.height, &mut notes)?;
    if info.format != Format::Tiff && info.frames > 1 {
        notes.push("it is an animation, and only its first picture is used".into());
    }
    let own = info.upright_resolution().map(|own| (own.x, own.y));
    let own = own.and_then(usable);
    let is_gray = info.channels == Channels::Gray;
    let pixels = on_paper(picture.width, picture.height, picture.pixels, is_gray)
        .ok_or_else(|| unreadable("it is not complete"))?;
    let mut frame = frame(pixels, own, rules, notes);
    frame.is_damaged = is_damaged;
    // Each program shows a damaged JPEG in its own way, and the notes are about this one.
    let is_copied = own.is_none_or(is_square) && !is_damaged && info.bits == 8;
    let jpeg = info.jpeg.filter(|jpeg| is_copied && !jpeg.is_lossless);
    let jpeg = jpeg.filter(|jpeg| matches!(jpeg.components, 1 | 3 | 4));
    frame.jpeg = jpeg.map(|jpeg| Jpeg {
        width: info.width,
        height: info.height,
        channels: jpeg.components,
        is_inverted: jpeg.components == 4 && jpeg.adobe_transform.is_some(),
        upright: upright(info.direction),
    });
    // The crate turned the colors of a CMYK picture into RGB.
    let channels = head_channels(&frame);
    frame.profile = profile::needed(profile, channels, &mut frame.notes);
    Ok(frame)
}

/// Says what is missing in a cut or damaged picture of `height` rows. The answer is whether
/// something is.
fn add_gaps(not_shown: &[NotShown], height: u32, notes: &mut Vec<String>) -> Result<bool> {
    let mut is_damaged = false;
    let mut good = height;
    for part in not_shown {
        // Without `_`, so that nobody misses a new kind.
        let (missing, at_least, why, instead) = match part {
            NotShown::Rows {
                missing,
                at_least,
                why,
                instead,
            } => (missing, *at_least, why, instead),
            // A page has 8 bits for each color.
            NotShown::Depth { .. }
            // PDF and SVG omissions do not indicate missing raster rows.
            | NotShown::Images { .. }
            | NotShown::Characters { .. }
            | NotShown::Fonts { .. }
            | NotShown::Annotations { .. }
            | NotShown::Outside { .. }
            | NotShown::Script
            | NotShown::Movement
            | NotShown::Html { .. }
            | NotShown::Parts { .. } => continue,
        };
        let reason = match why {
            Gap::EndMissing => "the file ends too early",
            Gap::Damaged => "the file is damaged",
        };
        if *missing == Some(0) {
            notes.push(format!("{reason}, but the picture is complete"));
            continue;
        }
        is_damaged = true;
        good = good.saturating_sub(at_least);
        notes.push(match (missing, instead, why) {
            (Some(rows), Instead::RowAbove, _) => {
                format!("damaged lines, each shown like the line above it: {rows} of {height}")
            }
            (Some(rows), _, _) => format!("{reason}, missing lines: {rows} of {height}"),
            (None, _, Gap::EndMissing) => format!("{reason}, so a part of the picture is missing"),
            (None, _, Gap::Damaged) => {
                let least = match at_least {
                    0 => String::new(),
                    rows => format!(", at least {rows} of {height} lines"),
                };
                format!("{reason}, so a part of the picture is missing or wrong{least}")
            }
        });
    }
    // Half a page can still be of use. Some lines that look good are in any data.
    if good <= height / 10 {
        return Err(unreadable("almost all of its lines are lost"));
    }
    Ok(is_damaged)
}

#[cfg(feature = "heic")]
fn heic(data: &[u8], rules: &Rules) -> Result<Frame> {
    use heic_rs::ChromaFormat::Yuv422;

    let head = craft_heif::probe(data).map_err(heic_error)?;
    // heic-rs 0.1.4 reads many of these with wrong colors, and without an
    // error.
    if heic_rs::probe(data).is_ok_and(|head| head.chroma == Yuv422) {
        let reason = "it is a HEIC picture with colors in the form 4:2:2, \
            which some cameras of Canon and Sony write";
        return Err(not_supported(reason));
    }
    let notes = rules.check(head.width, head.height)?;
    let options = craft_heif::Options {
        // The file consists of parts, and they can have more pixels than
        // the size that was checked.
        max_pixels: rules.most_pixels(),
        ..craft_heif::Options::default()
    };
    let image = craft_heif::decode(data, &options).map_err(heic_error)?;
    let (width, height) = (image.width, image.height);
    // This takes the data, because a large picture is there only once then.
    let pixels = image.data.into_iter();
    let pixels = pixels.map(|value| (value >> 8) as u8).collect();
    let pixels = match image.has_alpha {
        false => uturis_picture::Pixels::Rgb(pixels),
        true => uturis_picture::Pixels::Rgba(pixels),
    };
    let pixels = on_paper(width, height, pixels, false);
    let pixels = pixels.ok_or_else(|| unreadable("it is not complete"))?;
    let mut frame = frame(pixels, None, rules, notes);
    let channels = head_channels(&frame);
    frame.profile = profile::needed(image.icc, channels, &mut frame.notes);
    Ok(frame)
}

#[cfg(not(feature = "heic"))]
fn heic(_: &[u8], _: &Rules) -> Result<Frame> {
    let media_type = "image/heic".into();
    Err(FileError::Unsupported { media_type }.into())
}

/// A small picture of one frame. It has no more pixels than the frame itself.
pub fn preview(
    path: &Path,
    index: usize,
    size: (u32, u32),
    pixels: Option<u64>,
) -> Result<Picture> {
    let mut file = PictureFile::open(path)?;
    let rules = Rules {
        pixels,
        input_pixels: None,
        dpi: None,
        dpi_wins: false,
    };
    if index >= file.frame_count(&rules) {
        return Err(FileError::NoSuchPage { page: index + 1 }.into());
    }
    if let Content::Other(file) = &mut file.content
        && matches!(file.format(), Format::Jpeg | Format::Png | Format::Tiff)
    {
        return small_frame(file, index, size, &rules);
    }
    let Picture { pixels, dpi } = file.frame(index, &rules)?.picture;
    let image = match pixels {
        Pixels::Gray(image) => DynamicImage::from(image),
        Pixels::Rgb(image) => DynamicImage::from(image),
    };
    let (width, height) = (
        size.0.max(1).min(image.width()),
        size.1.max(1).min(image.height()),
    );
    let small = image.thumbnail(width, height);
    let pixels = match small {
        DynamicImage::ImageLuma8(image) => Pixels::Gray(image),
        other => Pixels::Rgb(other.into_rgb8()),
    };
    Ok(Picture { pixels, dpi })
}

fn small_frame(
    file: &mut uturis_picture::PictureFile<File>,
    index: usize,
    bounds: (u32, u32),
    rules: &Rules,
) -> Result<Picture> {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    let stop = Stop::new();
    let info = file.info(index, &stop).map_err(picture_error)?;
    rules.check(info.width, info.height)?;
    if info.channels == Channels::Cmyk
        && !matches!(&info.profile, Some(Profile::Icc(data)) if profile::fits(data, 4))
    {
        return Err(FileError::ColorsNotKnown.into());
    }
    let own = info
        .upright_resolution()
        .and_then(|own| usable((own.x, own.y)));
    let (page, dpi) = on_square_paper(info.upright_size(), own, rules, &mut Vec::new());
    let scale = (f64::from(bounds.0.max(1)) / f64::from(page.0))
        .min(f64::from(bounds.1.max(1)) / f64::from(page.1))
        .min(1.0);
    let side = |length| (f64::from(length) * scale).round().max(1.0) as u32;
    let (width, height) = (side(page.0), side(page.1));
    let request = Request::within(width.max(height))
        .of_frame(index)
        .with_gaps();
    let small = file.decode(&request, &stop).map_err(picture_error)?;
    add_gaps(&small.not_shown, info.height, &mut Vec::new())?;
    let is_gray = info.channels == Channels::Gray;
    let pixels = on_paper(small.width, small.height, small.pixels, is_gray)
        .ok_or_else(|| unreadable("it is not complete"))?;
    let pixels = match pixels {
        Pixels::Gray(image) => Pixels::Gray(image::imageops::thumbnail(&image, width, height)),
        Pixels::Rgb(image) => Pixels::Rgb(image::imageops::thumbnail(&image, width, height)),
    };
    Ok(Picture { pixels, dpi })
}

impl Rules {
    /// Above this a picture is refused. Between the limit and this it has a
    /// warning.
    fn most_pixels(&self) -> u64 {
        self.pixels
            .unwrap_or(u64::MAX)
            .saturating_mul(2)
            .min(self.input_pixels.unwrap_or(u64::MAX))
    }

    pub(super) fn check(&self, width: u32, height: u32) -> Result<Vec<String>> {
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 {
            return Err(unreadable("it has no pixels"));
        }
        if let Some(limit) = self.input_pixels
            && pixels > limit
        {
            return Err(FileError::InputTooLarge { pixels, limit }.into());
        }
        let limit = self.pixels.unwrap_or(u64::MAX);
        if pixels > self.most_pixels() {
            return Err(FileError::PictureTooLarge { pixels, limit }.into());
        }
        let is_large = pixels > limit;
        let note = || format!("it has {pixels} pixels, which is more than the limit of {limit}");
        Ok(is_large.then(note).into_iter().collect())
    }
}

/// How many channels the pixels of the page have.
fn head_channels(frame: &Frame) -> u8 {
    match (&frame.jpeg, &frame.picture.pixels) {
        (Some(jpeg), _) => jpeg.channels,
        (None, Pixels::Gray(_)) => 1,
        (None, Pixels::Rgb(_)) => 3,
    }
}

fn frame(pixels: Pixels, own: Option<(f32, f32)>, rules: &Rules, mut notes: Vec<String>) -> Frame {
    let size = match &pixels {
        Pixels::Gray(image) => image.dimensions(),
        Pixels::Rgb(image) => image.dimensions(),
    };
    let (size, dpi) = on_square_paper(size, own, rules, &mut notes);
    let pixels = match pixels {
        Pixels::Gray(image) => Pixels::Gray(stretched(image, size)),
        Pixels::Rgb(image) => Pixels::Rgb(stretched(image, size)),
    };
    Frame {
        picture: Picture { pixels, dpi },
        profile: None,
        jpeg: None,
        notes,
        is_damaged: false,
    }
}

fn on_square_paper(
    mut size: (u32, u32),
    own: Option<(f32, f32)>,
    rules: &Rules,
    notes: &mut Vec<String>,
) -> ((u32, u32), f32) {
    let set = rules.dpi.map(|dpi| (dpi, dpi));
    let without_own = set.unwrap_or_else(|| {
        let dpi = size.0 as f32 / PAGE_WIDTH;
        (dpi, dpi)
    });
    let own = own.filter(|_| set.is_none() || !rules.dpi_wins);
    let (mut x, mut y) = own.unwrap_or(without_own);
    // The pixels of a fax are higher than wide. A page has square ones.
    if !is_square((x, y)) {
        let side = |pixels: u32, dpi: f32| (pixels as f32 * x.max(y) / dpi).round() as u32;
        let larger = (side(size.0, x), side(size.1, y));
        // A mistake in these two numbers must not fill the memory, also if the
        // settings have no limit.
        let limited = Rules {
            pixels: rules.pixels.or(Some(USUAL_PIXELS)),
            ..*rules
        };
        if limited.check(larger.0, larger.1).is_ok() {
            size = larger;
        } else {
            notes.push(format!(
                "its resolution of {x} x {y} dpi is not used, because the picture would be too large"
            ));
            (x, y) = without_own;
        }
    }
    let dpi = x.max(y);
    if dpi < 70.0 {
        notes.push(format!(
            "it has only {dpi:.0} dpi, so its page is large and its text can be hard to read"
        ));
    }
    if dpi > 2400.0 {
        notes.push(format!(
            "it has {dpi:.0} dpi, so its page is small and its text can be missing"
        ));
    }
    (size, dpi)
}

/// Makes one side of a picture longer. The library can do this too, but it needs
/// 16 bytes for each pixel meanwhile.
fn stretched<P: Pixel<Subpixel = u8>>(
    image: ImageBuffer<P, Vec<u8>>,
    size: (u32, u32),
) -> ImageBuffer<P, Vec<u8>> {
    let old = image.dimensions();
    if size == old {
        return image;
    }
    // The middle of a new pixel, measured in old ones.
    let place = |index: u32, old: u32, new: u32| {
        let place = (index as f32 + 0.5) * (old as f32 / new as f32) - 0.5;
        place.clamp(0.0, (old - 1) as f32)
    };
    ImageBuffer::from_fn(size.0, size.1, |x, y| {
        let (x, y) = (place(x, old.0, size.0), place(y, old.1, size.1));
        interpolate_bilinear(&image, x, y).expect("the place is in the picture")
    })
}

fn is_square((x, y): (f32, f32)) -> bool {
    (x - y).abs() <= 0.02 * x.max(y)
}

/// White paper behind transparent parts. Nothing if the size does not fit.
fn on_paper(
    width: u32,
    height: u32,
    pixels: uturis_picture::Pixels,
    is_gray: bool,
) -> Option<Pixels> {
    use uturis_picture::Pixels::{Gray, Rgb, Rgba};
    let data = match pixels {
        Gray(data) => return GrayImage::from_raw(width, height, data).map(Pixels::Gray),
        Rgb(data) => return RgbImage::from_raw(width, height, data).map(Pixels::Rgb),
        Rgba(data) => data,
    };
    // In the same memory, because a large picture has no room for a second one.
    let mut data = data;
    let channels = if is_gray { 1 } else { 3 };
    let count = data.len() / 4;
    for index in 0..count {
        let alpha = u16::from(data[index * 4 + 3]);
        for channel in 0..channels {
            let value = u16::from(data[index * 4 + channel]);
            let value = (value * alpha + 255 * (255 - alpha)) / 255;
            data[index * channels + channel] = value as u8;
        }
    }
    data.truncate(count * channels);
    if is_gray {
        GrayImage::from_raw(width, height, data).map(Pixels::Gray)
    } else {
        RgbImage::from_raw(width, height, data).map(Pixels::Rgb)
    }
}

fn upright(direction: Direction) -> [f32; 6] {
    match direction {
        Direction::Upright => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        Direction::Mirror => [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        Direction::Turn180 => [-1.0, 0.0, 0.0, -1.0, 1.0, 1.0],
        Direction::Flip => [1.0, 0.0, 0.0, -1.0, 0.0, 1.0],
        Direction::Turn90Mirror => [0.0, -1.0, -1.0, 0.0, 1.0, 1.0],
        Direction::Turn90 => [0.0, -1.0, 1.0, 0.0, 0.0, 1.0],
        Direction::Turn270Mirror => [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        Direction::Turn270 => [0.0, 1.0, -1.0, 0.0, 1.0, 0.0],
    }
}

/// Many files have a resolution without a sense.
fn usable((x, y): (f32, f32)) -> Option<(f32, f32)> {
    let is_real = |dpi: f32| (2.0..100_000.0).contains(&dpi);
    (is_real(x) && is_real(y)).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::metadata::Orientation;
    use image::{DynamicImage, ImageFormat};
    use tiff::encoder::{TiffEncoder, colortype};
    use tiff::tags::Tag;

    use super::*;

    const RULES: Rules = Rules {
        pixels: None,
        input_pixels: None,
        dpi: None,
        dpi_wins: false,
    };

    fn first_frame(data: &[u8], rules: &Rules) -> Result<Frame> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), data).unwrap();
        PictureFile::open(file.path())?.frame(0, rules)
    }

    fn pixels(frame: &Frame) -> &[u8] {
        match &frame.picture.pixels {
            Pixels::Gray(image) => image.as_raw(),
            Pixels::Rgb(image) => image.as_raw(),
        }
    }

    fn error(data: &[u8]) -> Error {
        let frame = first_frame(data, &RULES);
        frame.err().expect("the picture has an error")
    }

    fn tiff() -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut data).unwrap();
        let mut image = encoder.new_image::<colortype::RGB8>(2, 3).unwrap();
        image.rows_per_strip(1).unwrap();
        let entries = image.encoder();
        entries.write_tag(Tag::PlanarConfiguration, 1_u16).unwrap();
        image.write_data(&[255; 18]).unwrap();
        data.into_inner()
    }

    #[test]
    fn a_wide_tile_with_an_unnamed_fourth_sample_keeps_its_colors() {
        // A two-by-two RGB picture in the top left of one tile. No ExtraSamples tag.
        let mut file = b"II*\0\x08\0\0\0".to_vec();
        let bits = 8 + 2 + 11 * 12 + 4;
        let tile = bits + 8;
        let entries: [(u16, u16, u32, u32); 11] = [
            (256, 4, 1, 2),
            (257, 4, 1, 2),
            (258, 3, 4, bits),
            (259, 3, 1, 1),
            (262, 3, 1, 2),
            (277, 3, 1, 4),
            (284, 3, 1, 1),
            (322, 4, 1, 16),
            (323, 4, 1, 16),
            (324, 4, 1, tile),
            (325, 4, 1, 1024),
        ];
        file.extend(11_u16.to_le_bytes());
        for (tag, kind, count, value) in entries {
            file.extend(tag.to_le_bytes());
            file.extend(kind.to_le_bytes());
            file.extend(count.to_le_bytes());
            file.extend(value.to_le_bytes());
        }
        file.extend([0; 4]);
        file.extend([8, 0].repeat(4));
        let mut data = [0; 1024];
        data[..8].copy_from_slice(&[255, 0, 0, 37, 0, 255, 0, 0]);
        data[64..72].copy_from_slice(&[0, 0, 255, 98, 1, 2, 3, 255]);
        file.extend(data);
        let frame = first_frame(&file, &RULES).unwrap();
        // Uturis treats the fourth sample as straight alpha. Depaper puts the page on white.
        assert_eq!(
            pixels(&frame),
            [255, 218, 218, 255, 255, 255, 157, 157, 255, 1, 2, 3]
        );
    }

    /// Changes an entry with one number.
    fn with_entry(mut data: Vec<u8>, tag: Tag, value: u16) -> Vec<u8> {
        let [low, high] = tag.to_u16().to_le_bytes();
        let is_entry =
            |part: &[u8]| matches!(part, [a, b, 3 | 4, 0, 1, 0, 0, 0] if (*a, *b) == (low, high));
        let at = data.windows(8).position(is_entry).unwrap() + 8;
        data[at..at + 2].copy_from_slice(&value.to_le_bytes());
        data
    }

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let image = DynamicImage::from(RgbImage::from_pixel(8, 8, image::Rgb([200, 0, 0])));
        let mut data = Cursor::new(Vec::new());
        image.write_to(&mut data, format).unwrap();
        data.into_inner()
    }

    /// Changes the part of a JPEG that has the size and the kind.
    fn jpeg_with(change: impl FnOnce(&mut [u8])) -> Vec<u8> {
        let mut data = encoded(ImageFormat::Jpeg);
        let is_head = |part: &[u8]| part == [0xff, 0xc0, 0, 17, 8];
        let at = data.windows(5).position(is_head).unwrap();
        change(&mut data[at..at + 5]);
        data
    }

    #[test]
    fn a_kind_that_depaper_does_not_support_is_not_called_damaged() {
        let compressed = |number| with_entry(tiff(), Tag::Compression, number);
        let mut bmp = encoded(ImageFormat::Bmp);
        // The compression, which stands for a JPEG inside.
        bmp[30] = 4;
        let files = [
            (compressed(3), "a fax with colors"),
            (compressed(6), "an old kind of JPEG"),
            (compressed(34661), "JBIG"),
            (compressed(34712), "JPEG 2000"),
            (compressed(34887), "LERC"),
            (compressed(50001), "WebP"),
            (compressed(60000), "the number 60000"),
            (
                with_entry(tiff(), Tag::PhotometricInterpretation, 8),
                "CIELab",
            ),
            (
                with_entry(tiff(), Tag::SamplesPerPixel, 50_000),
                "50000 values for each pixel",
            ),
            (bmp, "JPEG compression"),
            (jpeg_with(|head| head[4] = 12), "a JPEG with 12 bits"),
            (
                jpeg_with(|head| head[1] = 0xc5),
                "a JPEG with several sizes",
            ),
            (jpeg_with(|head| head[1] = 0xc9), "a JPEG with"),
        ];
        for (data, part) in files {
            let error = error(&data);
            let Error::File(FileError::PictureNotSupported { reason }) = &error else {
                panic!("{part}: {error}");
            };
            assert!(reason.contains(part), "{part}: {reason}");
            assert!(error.to_string().contains("another format"), "{error}");
        }
    }

    #[cfg(feature = "heic")]
    #[test]
    fn a_heic_file_with_another_codec_is_not_called_damaged() {
        let mut data = include_bytes!("../../../test-documents/files/page.heic").to_vec();
        // The page consists of several pictures. This says how they belong together.
        let at = data.windows(4).position(|part| part == b"grid").unwrap();
        data[at..at + 4].copy_from_slice(b"av01");
        let error = error(&data);
        assert!(
            matches!(error, Error::File(FileError::PictureNotSupported { .. })),
            "{error}"
        );
    }

    #[cfg(feature = "heic")]
    #[test]
    fn a_heic_file_with_half_of_the_colors_in_a_row_is_not_shown_with_wrong_ones() {
        let error = error(include_bytes!(
            "../../../test-documents/files/colors-422.heic"
        ));
        let Error::File(FileError::PictureNotSupported { reason }) = &error else {
            panic!("{error}");
        };
        assert!(reason.contains("4:2:2"), "{reason}");
    }

    #[cfg(feature = "heic")]
    #[test]
    fn the_parts_of_a_heic_file_count_for_the_limit() {
        let mut data = include_bytes!("../../../test-documents/files/page.heic").to_vec();
        // The page says that it is small. Its 12 parts still have 512 x 512 pixels.
        let sizes = [
            [1240_u32, 1754].map(u32::to_be_bytes).concat(),
            [1240_u16, 1754].map(u16::to_be_bytes).concat(),
        ];
        let small = [
            [64_u32, 64].map(u32::to_be_bytes).concat(),
            [64_u16, 64].map(u16::to_be_bytes).concat(),
        ];
        for (size, small) in sizes.iter().zip(&small) {
            let at = data.windows(size.len()).position(|part| part == size);
            data[at.unwrap()..][..size.len()].copy_from_slice(small);
        }
        let frame = first_frame(&data, &RULES).unwrap();
        let size = match &frame.picture.pixels {
            Pixels::Gray(image) => image.dimensions(),
            Pixels::Rgb(image) => image.dimensions(),
        };
        assert_eq!(size, (64, 64));
        let rules = Rules {
            pixels: Some(100_000),
            ..RULES
        };
        let error = first_frame(&data, &rules).err().unwrap();
        let Error::File(FileError::PictureNotSupported { reason }) = &error else {
            panic!("{error}");
        };
        assert!(reason.contains("pixel limit"), "{reason}");
    }

    #[test]
    fn a_picture_that_ends_too_early_is_damaged() {
        let mut files = vec![tiff()];
        files.extend([ImageFormat::Png, ImageFormat::Bmp, ImageFormat::Jpeg].map(encoded));
        for data in files {
            let error = error(&data[..data.len() / 4]);
            assert!(
                matches!(error, Error::File(FileError::Damaged { .. })),
                "{error}"
            );
        }
    }

    fn sample(name: &str) -> Vec<u8> {
        let folder = std::env::current_dir()
            .unwrap()
            .join("../test-documents/files/tiff");
        std::fs::read(folder.join(format!("{name}.tif"))).unwrap()
    }

    /// The files of `tiffcp` show the same as the plain ones.
    #[test]
    fn each_kind_of_tiff_file_shows_the_same_picture() {
        for (plain, names) in [
            (
                "lines",
                &[
                    "fax-1d",
                    "fax-1d-fill",
                    "fax-2d",
                    "fax-2d-reversed",
                    "fax-g4-reversed",
                    "zstd-reversed",
                ][..],
            ),
            (
                "colors",
                &["lzma", "zstd", "planes", "planes-tiles", "big", "big-end"],
            ),
            ("gray", &["lzma-tiles", "zstd-tiles", "lzw-reversed"]),
        ] {
            let plain_frame = first_frame(&sample(plain), &RULES).unwrap();
            let is_shown = pixels(&plain_frame).iter().any(|value| *value != 255);
            assert!(is_shown, "{plain}");
            for name in names {
                let frame = first_frame(&sample(&format!("{plain}-{name}")), &RULES).unwrap();
                assert!(pixels(&frame) == pixels(&plain_frame), "{plain}-{name}");
                assert_eq!(frame.picture.dpi, plain_frame.picture.dpi, "{plain}-{name}");
                assert_eq!((frame.notes, frame.is_damaged), (vec![], false), "{name}");
            }
        }
    }

    /// Many different pixels, so that each part of the file is long.
    fn photo() -> DynamicImage {
        let photo = RgbImage::from_fn(200, 100, |x, y| {
            let noise = (x * 7919 + y * 104_729).wrapping_mul(2_654_435_761) >> 25;
            image::Rgb([noise as u8, (x + 20) as u8, (y * 2) as u8])
        });
        photo.into()
    }

    fn file(format: ImageFormat) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        photo().write_to(&mut data, format).unwrap();
        data.into_inner()
    }

    #[test]
    fn the_rest_of_a_cut_or_damaged_picture_is_shown_and_named() {
        let cut = |format, share: usize| {
            let mut data = file(format);
            data.truncate(data.len() * share / 100);
            data
        };
        let damaged = |format| {
            let mut data = file(format);
            let middle = data.len() * 7 / 10;
            data[middle..middle + 8].fill(0x55);
            data
        };
        let whole = photo().into_rgb8();
        for (name, data, note) in [
            ("a cut PNG", cut(ImageFormat::Png, 60), "ends too early"),
            ("a cut JPEG", cut(ImageFormat::Jpeg, 60), "ends too early"),
            ("a cut TIFF", cut_tiff(60), "ends too early"),
            (
                "a damaged PNG",
                damaged(ImageFormat::Png),
                "missing or wrong",
            ),
        ] {
            let frame =
                first_frame(&data, &RULES).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(frame.is_damaged, "{name}");
            // Its own bytes could look different in each program.
            assert!(frame.jpeg.is_none(), "{name}");
            let notes = frame.notes.join("; ");
            assert!(notes.contains(note), "{name}: {notes}");
            let shown = pixels(&frame);
            let is_near = |(a, b): (&u8, &u8)| a.abs_diff(*b) < 60;
            let first = shown.iter().zip(whole.iter()).take(200 * 3 * 40);
            let near = first.filter(|pair| is_near(*pair)).count();
            assert!(near > 200 * 3 * 38, "{name}: {near}");
        }
        for data in [
            cut(ImageFormat::Png, 5),
            cut(ImageFormat::Jpeg, 8),
            cut_tiff(8),
        ] {
            let error = error(&data);
            let is_damaged = matches!(error, Error::File(FileError::Damaged { .. }));
            assert!(is_damaged, "{error}");
        }
        // Nothing is missing here, and the last mark is not a part of the picture.
        let mut png = file(ImageFormat::Png);
        png.truncate(png.len() - 12);
        let frame = first_frame(&png, &RULES).unwrap();
        assert!(!frame.is_damaged && pixels(&frame) == whole.as_raw());
    }

    /// A gray JPEG with squares of one color. A mark behind each row of squares lets a decoder
    /// go on after damage, as many scanners write it.
    fn jpeg_with_restarts(columns: u16, rows: u16) -> Vec<u8> {
        let part = |mark: u8, content: &[u8]| {
            let length = u16::try_from(content.len() + 2).unwrap().to_be_bytes();
            [&[0xff, mark], &length[..], content].concat()
        };
        let [high, low] = (rows * 8).to_be_bytes();
        let [left, right] = (columns * 8).to_be_bytes();
        // Twelve codes with 4 bits for the brightness, and one with 1 bit for "no details".
        let mut brightness = [0; 17];
        brightness[4] = 12;
        let mut details = [0; 17];
        (details[0], details[1]) = (0x10, 1);
        let mut file = [
            &b"\xff\xd8"[..],
            &part(0xdb, &[&[0][..], &[8; 64]].concat()),
            &part(0xc0, &[8, high, low, left, right, 1, 1, 0x11, 0]),
            &part(
                0xc4,
                &[&brightness[..], &(0..12).collect::<Vec<_>>()].concat(),
            ),
            &part(0xc4, &[&details[..], &[0]].concat()),
            &part(0xdd, &columns.to_be_bytes()),
            &part(0xda, &[1, 1, 0, 0, 63, 0]),
        ]
        .concat();
        for row in 0..rows {
            let (mut bits, mut before) = (String::new(), 0_i32);
            for column in 0..columns {
                let color = i32::from((row * 7 + column * 29) % 200) - 100;
                let step = color - before;
                before = color;
                let size = u32::BITS - step.unsigned_abs().leading_zeros();
                let number = if step < 0 {
                    step + (1 << size) - 1
                } else {
                    step
                };
                bits += &format!("{size:04b}");
                if size > 0 {
                    bits += &format!("{number:0width$b}", width = size as usize);
                }
                bits += "0";
            }
            while bits.len() % 8 != 0 {
                bits.push('1');
            }
            for byte in bits.as_bytes().chunks(8) {
                let byte = str::from_utf8(byte).unwrap();
                file.push(u8::from_str_radix(byte, 2).unwrap());
                if file.last() == Some(&0xff) {
                    file.push(0);
                }
            }
            file.extend([0xff, 0xd0 + (row % 8) as u8]);
        }
        let last = file.len() - 1;
        file[last] = 0xd9;
        file
    }

    /// The first mistake of a decoder is not the end of the page. The format has no checksum, so
    /// not every wrong byte has a note, and without restarts it can change all colors behind it.
    #[test]
    fn a_whole_jpeg_with_a_wrong_byte_near_its_start_is_imported() {
        for (good, has_restarts) in [
            (jpeg_with_restarts(40, 125), true),
            (file(ImageFormat::Jpeg), false),
        ] {
            let whole = first_frame(&good, &RULES).unwrap();
            assert!(!whole.is_damaged, "{:?}", whole.notes);
            let start = good.windows(2).position(|pair| pair == [0xff, 0xda]);
            // Behind the head of the pixels, in the first three rows of the squares.
            let places = (start.unwrap() + 15..).step_by(11).take(18);
            let mut noted = 0;
            for (place, change) in places.zip([0x01, 0x7f, 0xff].into_iter().cycle()) {
                let mut data = good.clone();
                data[place] ^= change;
                let frame = first_frame(&data, &RULES);
                let frame = frame.unwrap_or_else(|error| panic!("{place}: {error}"));
                noted += usize::from(frame.is_damaged);
                let same = pixels(&frame).iter().zip(pixels(&whole));
                let same = same.filter(|(one, other)| one == other).count();
                assert!(
                    !has_restarts || same > pixels(&whole).len() * 98 / 100,
                    "{place}: {same}"
                );
            }
            assert!(!has_restarts || noted > 9, "{noted}");
        }
    }

    /// The decoder goes on after a wrong byte, so the lines behind it are not lost.
    #[test]
    fn a_page_with_a_wrong_byte_and_without_its_end_is_not_almost_empty() {
        let good = jpeg_with_restarts(40, 125);
        let whole = first_frame(&good, &RULES).unwrap();
        assert!(!whole.is_damaged, "{:?}", whole.notes);
        let mut data = good.clone();
        let start = data.windows(2).position(|pair| pair == [0xff, 0xda]);
        // In the third row of the squares.
        let start = start.unwrap();
        let mut marks = data[start..].windows(2).enumerate();
        let second = marks.find(|(_, pair)| *pair == [0xff, 0xd1]).unwrap().0;
        data[start + second + 6] ^= 0x7f;
        data.truncate(data.len() * 95 / 100);
        let frame = first_frame(&data, &RULES).unwrap_or_else(|error| panic!("{error}"));
        assert!(frame.is_damaged && frame.jpeg.is_none());
        let same = pixels(&frame).iter().zip(pixels(&whole));
        let same = same.filter(|(one, other)| one == other).count();
        let all = pixels(&whole).len();
        assert!(same > all * 9 / 10, "{same} of {all}: {:?}", frame.notes);
    }

    #[test]
    fn omitted_drawing_features_are_not_damaged_rows() {
        let omissions = [
            NotShown::Outside { count: 1 },
            NotShown::Script,
            NotShown::Movement,
            NotShown::Html { count: 1 },
            NotShown::Parts { count: 1 },
        ];
        let mut notes = Vec::new();
        assert!(!add_gaps(&omissions, 1, &mut notes).unwrap());
        assert!(notes.is_empty());
    }

    /// Nobody knows how many rows of a damaged PNG are right, and only that some are not
    /// there. An almost empty page would look like a success.
    #[test]
    fn a_picture_with_a_tenth_of_its_rows_is_refused() {
        let gap = |at_least, missing| NotShown::Rows {
            missing,
            at_least,
            why: Gap::Damaged,
            instead: Instead::White,
        };
        for (gaps, is_refused) in [
            (vec![gap(89, None)], false),
            (vec![gap(90, None)], true),
            (vec![gap(90, Some(90))], true),
            (vec![gap(50, Some(50)), gap(45, None)], true),
            (vec![gap(0, None)], false),
        ] {
            let result = add_gaps(&gaps, 100, &mut Vec::new());
            assert_eq!(result.is_err(), is_refused, "{gaps:?}");
        }
        let mut notes = Vec::new();
        add_gaps(&[gap(50, None)], 100, &mut notes).unwrap();
        assert!(
            notes[0].ends_with("missing or wrong, at least 50 of 100 lines"),
            "{notes:?}"
        );
    }

    /// Its list is in front of the pixels, so it is still there if the end is missing.
    fn cut_tiff(share: usize) -> Vec<u8> {
        const STRIPS: u32 = 20;
        let photo = photo().into_rgb8();
        let strip = photo.as_raw().len() as u32 / STRIPS;
        // The three depths of the colors, and the places and the lengths of the strips.
        let more = 8 + 2 + 9 * 12 + 4;
        let (places, lengths) = (more + 6, more + 6 + 4 * STRIPS);
        let first = lengths + 4 * STRIPS;
        let entries = [
            (256_u16, 3_u16, 1, photo.width()),
            (257, 3, 1, photo.height()),
            (258, 3, 3, more),
            (259, 3, 1, 1),
            (262, 3, 1, 2),
            (273, 4, STRIPS, places),
            (277, 3, 1, 3),
            (278, 3, 1, photo.height() / STRIPS),
            (279, 4, STRIPS, lengths),
        ];
        let mut data = b"II*\0\x08\0\0\0\x09\0".to_vec();
        for (tag, kind, count, value) in entries {
            data.extend([tag.to_le_bytes(), kind.to_le_bytes()].concat());
            data.extend([count.to_le_bytes(), value.to_le_bytes()].concat());
        }
        data.extend([0, 0, 0, 0, 8, 0, 8, 0, 8, 0]);
        data.extend(
            (0..STRIPS).flat_map(|strip_index| (first + strip_index * strip).to_le_bytes()),
        );
        data.extend((0..STRIPS).flat_map(|_| strip.to_le_bytes()));
        data.extend(photo.as_raw());
        data.truncate(data.len() * share / 100);
        data
    }

    #[test]
    fn the_import_pixel_limit_checks_dimensions_before_reading_any_pixels() {
        let rules = Rules {
            input_pixels: Some(100_000_000),
            ..RULES
        };
        assert!(rules.check(10_000, 10_000).is_ok());
        assert_eq!(
            rules.check(40_000, 40_000),
            Err(Error::File(FileError::InputTooLarge {
                pixels: 1_600_000_000,
                limit: 100_000_000,
            }))
        );
    }

    #[test]
    fn the_import_pixel_limit_counts_each_page_in_an_unconverted_tiff() {
        let mut data = Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut data).unwrap();
        let first = encoder.new_image::<colortype::Gray8>(4, 4).unwrap();
        first.write_data(&[10; 16]).unwrap();
        let second = encoder.new_image::<colortype::Gray8>(4, 5).unwrap();
        second.write_data(&[90; 20]).unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), data.into_inner()).unwrap();
        assert!(check_dimensions(file.path(), 20).is_ok());
        assert_eq!(
            check_dimensions(file.path(), 19),
            Err(Error::File(FileError::InputTooLarge {
                pixels: 20,
                limit: 19,
            }))
        );
    }

    #[test]
    fn a_file_with_a_damaged_list_of_frames_shows_the_first_ones() {
        let mut data = Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new(&mut data).unwrap();
        for shade in [10, 90] {
            let image = encoder.new_image::<colortype::Gray8>(4, 4).unwrap();
            image.write_data(&[shade; 16]).unwrap();
        }
        let mut data = data.into_inner();
        let open = |data: &[u8]| {
            let file = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(file.path(), data).unwrap();
            PictureFile::open(file.path()).unwrap()
        };
        let mut whole = open(&data);
        assert_eq!(
            (whole.frame_count(&RULES), whole.lacks_frames()),
            (2, false)
        );
        // Where the second list is: behind the entries of the first one.
        let list = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        let count = usize::from(u16::from_le_bytes([data[list], data[list + 1]]));
        let next = list + 2 + 12 * count;
        data[next..next + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut damaged = open(&data);
        assert_eq!(
            (damaged.frame_count(&RULES), damaged.lacks_frames()),
            (1, true)
        );
        assert_eq!(pixels(&damaged.frame(0, &RULES).unwrap()), [10; 16]);
    }

    #[test]
    fn a_page_has_square_pixels_unless_it_would_be_too_large() {
        let gray = GrayImage::from_fn(100, 60, |x, y| image::Luma([(x * y % 256) as u8]));
        let page = |own, rules: &Rules| {
            let pixels = Pixels::Gray(gray.clone());
            let Frame { picture, notes, .. } = frame(pixels, Some(own), rules, Vec::new());
            let Pixels::Gray(pixels) = picture.pixels else {
                panic!("the picture has colors");
            };
            (pixels, picture.dpi, notes)
        };
        let rules = Rules {
            pixels: Some(100_000),
            ..RULES
        };
        for (own, size) in [((204.0, 98.0), (100, 125)), ((100.0, 300.0), (300, 60))] {
            let (pixels, dpi, notes) = page(own, &rules);
            assert_eq!(pixels.dimensions(), size);
            assert_eq!((dpi, notes), (own.0.max(own.1), vec![]));
            let filter = image::imageops::FilterType::Triangle;
            let other = image::imageops::resize(&gray, size.0, size.1, filter);
            let is_near = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= 1;
            assert!(pixels.iter().zip(other.iter()).all(is_near), "{own:?}");
        }

        let large = [(2.0, 2000.0), (2000.0, 2.0), (f32::MIN_POSITIVE, f32::MAX)];
        for own in large {
            let (pixels, dpi, notes) = page(own, &rules);
            assert!(pixels == gray, "{own:?}");
            assert_eq!(dpi, 100.0 / PAGE_WIDTH);
            assert!(notes[0].contains("is not used"), "{notes:?}");
            let set = Rules {
                dpi: Some(150.0),
                ..rules
            };
            assert_eq!(page(own, &set).1, 150.0);
        }
        let (_, dpi, notes) = page((4800.0, 4800.0), &rules);
        assert_eq!(dpi, 4800.0);
        assert!(notes[0].contains("text can be missing"), "{notes:?}");
        // Without a limit for the file.
        assert_eq!(page((204.0, 98.0), &RULES).0.dimensions(), (100, 125));
        let (pixels, _, notes) = page((1.0, 1e6), &RULES);
        assert!(
            pixels == gray && notes[0].contains("is not used"),
            "{notes:?}"
        );
    }

    #[test]
    fn all_orientations_lead_to_the_same_upright_picture() {
        // One dark pixel at the top left of the upright picture.
        for value in 1..=8_u8 {
            let direction = Direction::from_exif(value.into()).unwrap();
            let mut image = GrayImage::from_pixel(2, 2, image::Luma([255]));
            let [a, b, c, d, e, f] = upright(direction);
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                // The middle of the stored pixel, from the bottom left corner.
                let (u, v) = (0.25 + 0.5 * x as f32, 0.75 - 0.5 * y as f32);
                let (left, up) = (a * u + c * v + e, b * u + d * v + f);
                if left < 0.5 && up > 0.5 {
                    image.put_pixel(x, y, image::Luma([0]));
                }
            }
            let mut image = DynamicImage::from(image);
            image.apply_orientation(Orientation::from_exif(value).unwrap());
            let dark: Vec<_> = image.into_luma8().into_raw();
            assert_eq!(dark, [0, 255, 255, 255], "{value}");
        }
    }
}
