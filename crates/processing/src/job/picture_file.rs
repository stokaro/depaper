//! Files with pictures: what they show, how large it is, and which way is up.

use std::io::Cursor;
use std::path::Path;

use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, GrayImage, ImageDecoder, ImageError, ImageFormat};
use image::{ImageReader, Limits, RgbImage};
use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::{CompressionMethod, PhotometricInterpretation, Tag};
use tiff::{TiffError, TiffUnsupportedError};

use super::picture::{Picture, Pixels};
use super::profile;
use crate::error::{Error, FileError, Result};
use crate::processing::cannot_read;

/// Width of an A4 page in inches.
const PAGE_WIDTH: f32 = 595.276 / 72.0;
/// A picture with more pixels does not fit into the memory of one process, also
/// if the settings have no limit.
const MOST_BYTES: u64 = 4 << 30;
const RARE_JPEG: &str = "it is a JPEG of a rare kind";

pub struct PictureFile {
    data: Vec<u8>,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Heic,
    Tiff,
    Other(ImageFormat),
}

/// What the settings say about pictures.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// The most pixels, without a warning.
    pub pixels: Option<u64>,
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

fn unreadable(error: impl std::fmt::Display) -> Error {
    let reason = crate::child::plain(&error.to_string());
    Error::damaged(format!("the picture cannot be read: {reason}"))
}

fn not_supported(reason: impl std::fmt::Display) -> Error {
    let reason = crate::child::plain(&reason.to_string());
    FileError::PictureNotSupported { reason }.into()
}

/// The libraries tell a file with a mistake from one that they cannot read.
fn image_error(error: ImageError) -> Error {
    match error {
        ImageError::Unsupported(error) => not_supported(error),
        error => unreadable(error),
    }
}

fn tiff_error(error: TiffError) -> Error {
    match error {
        TiffError::UnsupportedError(TiffUnsupportedError::UnsupportedCompressionMethod(method)) => {
            not_supported(compression(method))
        }
        TiffError::UnsupportedError(error) => not_supported(error),
        error => unreadable(error),
    }
}

/// The numbers are those of libtiff, which most programs use for TIFF files.
fn compression(method: CompressionMethod) -> String {
    let name = match method.to_u16() {
        3 => "fax group 3",
        6 => "an old kind of JPEG",
        34661 => "JBIG",
        34712 => "JPEG 2000",
        34887 => "LERC",
        34925 => "LZMA",
        50000 => "Zstandard",
        50001 => "WebP",
        number => return format!("its compression has the number {number}"),
    };
    format!("its compression is {name}")
}

#[cfg(feature = "heic")]
fn heic_error(error: heif_oxide::HeifError) -> Error {
    use heif_oxide::HeifError::{Unsupported, UnsupportedCodec};
    match error {
        Unsupported(_) | UnsupportedCodec(_) => not_supported(error),
        error => unreadable(error),
    }
}

impl PictureFile {
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|error| cannot_read(&error))?;
        if data.is_empty() {
            return Err(FileError::Empty.into());
        }
        let kind = if data.get(4..8) == Some(b"ftyp") {
            Kind::Heic
        } else {
            match image::guess_format(&data)
                .map_err(|_| not_supported("its format is not known"))?
            {
                ImageFormat::Tiff => Kind::Tiff,
                format => Kind::Other(format),
            }
        };
        Ok(Self { data, kind })
    }

    /// The bytes of the file, for a copy of a JPEG.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Whether the picture already lost something when it was compressed.
    pub fn is_lossy(&self) -> bool {
        use ImageFormat::{Jpeg, WebP};
        matches!(self.kind, Kind::Heic | Kind::Other(Jpeg | WebP))
    }

    pub fn frame_count(&self) -> Result<usize> {
        const MOST_FRAMES: usize = 10_000;
        if self.kind != Kind::Tiff {
            return Ok(1);
        }
        let mut decoder = Decoder::new(Cursor::new(&self.data)).map_err(tiff_error)?;
        let mut count = 1;
        while decoder.more_images() {
            decoder.next_image().map_err(tiff_error)?;
            count += 1;
            // The list of the frames can run in a circle.
            if count > MOST_FRAMES {
                return Err(Error::damaged("the picture has too many frames"));
            }
        }
        Ok(count)
    }

    pub fn frame(&self, index: usize, rules: &Rules) -> Result<Frame> {
        match self.kind {
            Kind::Heic => self.heic(rules),
            Kind::Tiff => self.tiff(index, rules),
            Kind::Other(format) => self.other(format, rules),
        }
    }

    fn other(&self, format: ImageFormat, rules: &Rules) -> Result<Frame> {
        let is_jpeg = format == ImageFormat::Jpeg;
        // The library calls some rare kinds damaged.
        let is_rare = is_jpeg && is_rare_jpeg(&self.data);
        let problem = |error| match error {
            ImageError::Unsupported(_) if is_jpeg => not_supported(RARE_JPEG),
            ImageError::Decoding(_) if is_rare => not_supported(RARE_JPEG),
            error => image_error(error),
        };
        let reader = ImageReader::with_format(Cursor::new(&self.data), format);
        let mut decoder = reader.into_decoder().map_err(problem)?;
        let (width, height) = decoder.dimensions();
        let mut notes = rules.check(width, height)?;
        let mut limits = Limits::no_limits();
        limits.max_alloc = Some(MOST_BYTES);
        decoder.set_limits(limits).map_err(problem)?;
        let orientation = decoder.orientation().map_err(problem)?;
        let profile = decoder.icc_profile().ok().flatten();
        let exif = decoder.exif_metadata().ok().flatten();
        let head = match format {
            ImageFormat::Jpeg => jpeg_head(&self.data),
            _ => None,
        };
        let is_cmyk = head.as_ref().is_some_and(|head| head.channels == 4);
        if is_cmyk
            && !profile
                .as_deref()
                .is_some_and(|data| profile::fits(data, 4))
        {
            return Err(FileError::ColorsNotKnown.into());
        }
        let mut image = DynamicImage::from_decoder(decoder).map_err(problem)?;
        image.apply_orientation(orientation);
        let own = match format {
            ImageFormat::Png => png_resolution(&self.data),
            ImageFormat::Bmp => bmp_resolution(&self.data),
            ImageFormat::Jpeg => jpeg_resolution(&self.data),
            _ => None,
        };
        let own = own.or_else(|| exif_resolution(exif.as_deref()?));
        let own = own.map(|(x, y)| {
            if is_on_its_side(orientation) {
                (y, x)
            } else {
                (x, y)
            }
        });
        if format == ImageFormat::Jpeg && !has_end(&self.data) {
            notes.push("the file ends too early, so a part of the picture is missing".into());
        }
        if self.is_animated(format) {
            notes.push("it is an animation, and only its first picture is used".into());
        }
        let mut frame = frame(image, own, rules, notes);
        let is_square = own.is_none_or(is_square);
        frame.jpeg = head.filter(|_| is_square).map(|head| Jpeg {
            upright: upright(orientation),
            ..head
        });
        // The library turned the colors of a CMYK picture into RGB.
        let channels = head_channels(&frame);
        frame.profile = profile::needed(profile, channels, &mut frame.notes);
        Ok(frame)
    }

    fn is_animated(&self, format: ImageFormat) -> bool {
        use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
        let data = || Cursor::new(self.data.as_slice());
        match format {
            ImageFormat::Gif => GifDecoder::new(data())
                .is_ok_and(|decoder| decoder.into_frames().take(2).count() > 1),
            ImageFormat::WebP => {
                WebPDecoder::new(data()).is_ok_and(|decoder| decoder.has_animation())
            }
            _ => false,
        }
    }

    #[cfg(feature = "heic")]
    fn heic(&self, rules: &Rules) -> Result<Frame> {
        use heif_oxide::Pixels as Heic;
        let head = heif_oxide::read_metadata(&self.data).map_err(heic_error)?;
        let notes = rules.check(head.width, head.height)?;
        // The size was checked with the limit of the settings.
        let mut limits = heif_oxide::Limits::default();
        limits.max_pixels = usize::MAX;
        let image = heif_oxide::decode_bytes_with(&self.data, &limits).map_err(heic_error)?;
        let (width, height) = (image.width, image.height);
        let narrow = |values: Vec<u16>| values.iter().map(|value| (value >> 8) as u8).collect();
        let image = match image.pixels {
            Heic::Rgb8(pixels) => RgbImage::from_raw(width, height, pixels).map(Into::into),
            Heic::Rgb16(pixels) => {
                RgbImage::from_raw(width, height, narrow(pixels)).map(Into::into)
            }
            Heic::Rgba8(pixels) => {
                image::RgbaImage::from_raw(width, height, pixels).map(Into::into)
            }
            Heic::Rgba16(pixels) => {
                image::RgbaImage::from_raw(width, height, narrow(pixels)).map(Into::into)
            }
        };
        let image = image.ok_or_else(|| unreadable("it is not complete"))?;
        Ok(frame(image, None, rules, notes))
    }

    #[cfg(not(feature = "heic"))]
    fn heic(&self, _: &Rules) -> Result<Frame> {
        let media_type = "image/heic".into();
        Err(FileError::Unsupported { media_type }.into())
    }

    fn tiff(&self, index: usize, rules: &Rules) -> Result<Frame> {
        let mut decoder = Decoder::new(Cursor::new(&self.data)).map_err(tiff_error)?;
        for _ in 0..index {
            decoder.next_image().map_err(tiff_error)?;
        }
        let (width, height) = decoder.dimensions().map_err(tiff_error)?;
        let notes = rules.check(width, height)?;
        let number =
            |decoder: &mut Decoder<_>, tag| decoder.find_tag_unsigned::<u16>(tag).ok().flatten();
        let kind = number(&mut decoder, Tag::PhotometricInterpretation);
        let is_palette = kind == Some(PhotometricInterpretation::RGBPalette.to_u16());
        let palette = decoder
            .find_tag_unsigned_vec::<u16>(Tag::ColorMap)
            .ok()
            .flatten();
        let resolution = tiff_resolution(&mut decoder);
        let orientation = number(&mut decoder, Tag::Orientation);
        let orientation = orientation.and_then(|value| Orientation::from_exif(value as u8));
        let orientation = orientation.unwrap_or(Orientation::NoTransforms);
        let profile = decoder.find_tag(Tag::IccProfile).ok().flatten();
        let profile = profile.and_then(|value| value.into_u8_vec().ok());
        let mut image = if is_palette {
            let palette = palette.ok_or_else(|| unreadable("its palette is missing"))?;
            let changed =
                without_palette(&self.data, index).ok_or_else(|| unreadable("palette"))?;
            let mut decoder = Decoder::new(Cursor::new(&changed)).map_err(tiff_error)?;
            for _ in 0..index {
                decoder.next_image().map_err(tiff_error)?;
            }
            tiff_image(decoder, Some(&palette), None)?
        } else {
            tiff_image(decoder, None, profile.as_deref())?
        };
        image.apply_orientation(orientation);
        let is_turned = is_on_its_side(orientation);
        let resolution = resolution.map(|(x, y)| if is_turned { (y, x) } else { (x, y) });
        let mut frame = frame(image, resolution, rules, notes);
        let channels = head_channels(&frame);
        frame.profile = profile::needed(profile, channels, &mut frame.notes);
        Ok(frame)
    }
}

/// A small picture of one frame. It has no more pixels than the frame itself.
pub fn preview(
    path: &Path,
    index: usize,
    size: (u32, u32),
    pixels: Option<u64>,
) -> Result<Picture> {
    let file = PictureFile::open(path)?;
    if index >= file.frame_count()? {
        return Err(FileError::NoSuchPage { page: index + 1 }.into());
    }
    let rules = Rules {
        pixels,
        dpi: None,
        dpi_wins: false,
    };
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

/// The decoder fills a part that is missing with one color. The marks for the
/// start and the end of the pixels cannot stand between them.
fn has_end(data: &[u8]) -> bool {
    let last = |mark: [u8; 2]| data.windows(2).rposition(|pair| pair == mark);
    last([0xff, 0xda]) < last([0xff, 0xd9])
}

impl Rules {
    fn check(&self, width: u32, height: u32) -> Result<Vec<String>> {
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 {
            return Err(unreadable("it has no pixels"));
        }
        let limit = self.pixels.unwrap_or(u64::MAX);
        if pixels > limit.saturating_mul(2) {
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

fn frame(
    image: DynamicImage,
    own: Option<(f32, f32)>,
    rules: &Rules,
    mut notes: Vec<String>,
) -> Frame {
    let image = on_paper(image);
    let set = rules.dpi.map(|dpi| (dpi, dpi));
    let (x, y) = match rules.dpi_wins {
        true => set.or(own),
        false => own.or(set),
    }
    .unwrap_or_else(|| {
        let dpi = image.width() as f32 / PAGE_WIDTH;
        (dpi, dpi)
    });
    // The pixels of a fax are higher than wide. A page has square ones.
    let image = if is_square((x, y)) {
        image
    } else {
        let side = |pixels: u32, dpi: f32| (pixels as f32 * x.max(y) / dpi).round() as u32;
        let (width, height) = (side(image.width(), x), side(image.height(), y));
        image.resize_exact(width, height, image::imageops::FilterType::Triangle)
    };
    let dpi = x.max(y);
    if dpi < 70.0 {
        notes.push(format!(
            "it has only {dpi:.0} dpi, so its page is large and its text can be hard to read"
        ));
    }
    let pixels = match image {
        DynamicImage::ImageLuma8(image) => Pixels::Gray(image),
        other => Pixels::Rgb(other.into_rgb8()),
    };
    Frame {
        picture: Picture { pixels, dpi },
        profile: None,
        jpeg: None,
        notes,
    }
}

fn is_square((x, y): (f32, f32)) -> bool {
    (x - y).abs() <= 0.02 * x.max(y)
}

/// Eight bits for each channel, and white paper behind transparent parts.
fn on_paper(image: DynamicImage) -> DynamicImage {
    match image {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_) => image,
        DynamicImage::ImageLuma16(_) => image.into_luma8().into(),
        image if image.color().has_alpha() => {
            let has_color = image.color().has_color();
            let image = image.into_rgba8();
            let (width, height) = image.dimensions();
            let mut data = image.into_raw();
            let count = data.len() / 4;
            for index in 0..count {
                let alpha = u16::from(data[index * 4 + 3]);
                for channel in 0..3 {
                    let value = u16::from(data[index * 4 + channel]);
                    let value = (value * alpha + 255 * (255 - alpha)) / 255;
                    data[index * 3 + channel] = value as u8;
                }
            }
            data.truncate(count * 3);
            let image = RgbImage::from_raw(width, height, data).map(DynamicImage::from);
            let image = image.unwrap_or_default();
            if has_color {
                image
            } else {
                image.into_luma8().into()
            }
        }
        image => image.into_rgb8().into(),
    }
}

fn is_on_its_side(orientation: Orientation) -> bool {
    use Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
    matches!(
        orientation,
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
    )
}

fn upright(orientation: Orientation) -> [f32; 6] {
    match orientation {
        Orientation::NoTransforms => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        Orientation::FlipHorizontal => [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        Orientation::Rotate180 => [-1.0, 0.0, 0.0, -1.0, 1.0, 1.0],
        Orientation::FlipVertical => [1.0, 0.0, 0.0, -1.0, 0.0, 1.0],
        Orientation::Rotate90FlipH => [0.0, -1.0, -1.0, 0.0, 1.0, 1.0],
        Orientation::Rotate90 => [0.0, -1.0, 1.0, 0.0, 0.0, 1.0],
        Orientation::Rotate270FlipH => [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        Orientation::Rotate270 => [0.0, 1.0, -1.0, 0.0, 1.0, 0.0],
    }
}

/// Decodes a frame. A palette has all values of red first, then green and blue.
fn tiff_image(
    mut decoder: Decoder<Cursor<&Vec<u8>>>,
    palette: Option<&[u16]>,
    profile: Option<&[u8]>,
) -> Result<DynamicImage> {
    use tiff::ColorType::{CMYK, Gray, GrayA, RGB, RGBA, YCbCr};
    let unknown = || not_supported("its colors are stored in a rare way");
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = MOST_BYTES as usize;
    limits.intermediate_buffer_size = MOST_BYTES as usize;
    decoder = decoder.with_limits(limits);
    let (width, height) = decoder.dimensions().map_err(tiff_error)?;
    let kind = decoder.colortype().map_err(tiff_error)?;
    let mut buffer = DecodingResult::U8(Vec::new());
    let layout = decoder
        .read_image_to_buffer(&mut buffer)
        .map_err(tiff_error)?;
    if layout.planes > 1 {
        return Err(not_supported("each of its colors is stored alone"));
    }
    let pixels: Vec<u8> = match buffer {
        DecodingResult::U8(values) => values,
        DecodingResult::U16(values) if palette.is_none() => {
            values.iter().map(|value| (value >> 8) as u8).collect()
        }
        _ => return Err(unknown()),
    };
    let image = match (kind, palette) {
        (Gray(bits @ (1 | 2 | 4 | 8)), palette) => {
            let values = spread(&pixels, width, bits);
            if let Some(palette) = palette {
                let count = palette.len() / 3;
                let color = |value: &u8| {
                    let value = usize::from(*value);
                    [0, 1, 2].map(|channel| {
                        let place = value + channel * count;
                        let entry = palette.get(place).filter(|_| value < count);
                        entry.map_or(0, |entry| (entry >> 8) as u8)
                    })
                };
                let colors = values.iter().flat_map(color).collect();
                RgbImage::from_raw(width, height, colors).map(DynamicImage::from)
            } else {
                let step = 255 / ((1_u16 << bits) - 1) as u8;
                let values = values.iter().map(|value| value * step).collect();
                GrayImage::from_raw(width, height, values).map(DynamicImage::from)
            }
        }
        (Gray(16), None) => GrayImage::from_raw(width, height, pixels).map(Into::into),
        (GrayA(8 | 16), None) => {
            image::GrayAlphaImage::from_raw(width, height, pixels).map(Into::into)
        }
        (RGB(8 | 16), None) => RgbImage::from_raw(width, height, pixels).map(Into::into),
        (RGBA(8 | 16), None) => image::RgbaImage::from_raw(width, height, pixels).map(Into::into),
        (YCbCr(8), None) => {
            let colors = pixels.as_chunks::<3>().0.iter().flat_map(|color| {
                let [light, blue, red] = color.map(f32::from);
                let (blue, red) = (blue - 128.0, red - 128.0);
                let green = light - 0.344_136 * blue - 0.714_136 * red;
                [light + 1.402 * red, green, light + 1.772 * blue].map(|value| value.round() as u8)
            });
            RgbImage::from_raw(width, height, colors.collect()).map(Into::into)
        }
        (CMYK(8 | 16), None) => {
            if !profile.is_some_and(|data| profile::fits(data, 4)) {
                return Err(FileError::ColorsNotKnown.into());
            }
            let colors = pixels.as_chunks::<4>().0.iter().flat_map(|color| {
                let [cyan, magenta, yellow, black] = color.map(|ink| 255 - u16::from(ink));
                [cyan, magenta, yellow].map(|light| (light * black / 255) as u8)
            });
            RgbImage::from_raw(width, height, colors.collect()).map(Into::into)
        }
        _ => return Err(unknown()),
    };
    image.ok_or_else(|| unreadable("it is not complete"))
}

/// One byte for each value. The lines of a TIFF file begin at a new byte.
fn spread(packed: &[u8], width: u32, bits: u8) -> Vec<u8> {
    if bits == 8 {
        return packed.to_vec();
    }
    let in_byte = 8 / usize::from(bits);
    let width = width as usize;
    let lines = packed.chunks(width.div_ceil(in_byte));
    let lines = lines.flat_map(|line| {
        (0..width).map(move |x| {
            let byte = line.get(x / in_byte).copied().unwrap_or(0);
            let shift = 8 - usize::from(bits) * (x % in_byte + 1);
            byte >> shift & ((1_u16 << bits) - 1) as u8
        })
    });
    lines.collect()
}

/// The library does not know palettes. This copy of the file says that the
/// numbers of the colors are shades of gray.
fn without_palette(data: &[u8], index: usize) -> Option<Vec<u8>> {
    let lists = Lists::new(data)?;
    let mut list = lists.first()?;
    for _ in 0..index {
        list = lists.next(list)?;
    }
    let entry = lists.entry(list, Tag::PhotometricInterpretation.to_u16())?;
    let mut copy = data.to_vec();
    let black_is_zero = if lists.is_little { [1, 0] } else { [0, 1] };
    copy.get_mut(entry + 8..entry + 10)?
        .copy_from_slice(&black_is_zero);
    Some(copy)
}

/// The lists of entries in a TIFF file. EXIF data has the same form.
struct Lists<'a> {
    data: &'a [u8],
    is_little: bool,
}

impl<'a> Lists<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let is_little = match data.get(..4)? {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return None,
        };
        Some(Self { data, is_little })
    }

    fn number(&self, at: usize, size: usize) -> Option<usize> {
        let bytes = self.data.get(at..at.checked_add(size)?)?.iter();
        let add = |sum: usize, byte: &u8| (sum << 8) | usize::from(*byte);
        Some(if self.is_little {
            bytes.rev().fold(0, add)
        } else {
            bytes.fold(0, add)
        })
    }

    fn first(&self) -> Option<usize> {
        self.number(4, 4)
    }

    fn next(&self, list: usize) -> Option<usize> {
        let count = self.number(list, 2)?;
        self.number(list + 2 + count * 12, 4)
    }

    /// The place of an entry with this number.
    fn entry(&self, list: usize, wanted: u16) -> Option<usize> {
        let count = self.number(list, 2)?;
        let mut entries = (0..count).map(|entry| list + 2 + entry * 12);
        entries.find(|entry| self.number(*entry, 2) == Some(wanted.into()))
    }

    fn fraction(&self, list: usize, wanted: u16) -> Option<f32> {
        let place = self.number(self.entry(list, wanted)? + 8, 4)?;
        let (above, below) = (
            self.number(place, 4)?,
            self.number(place.checked_add(4)?, 4)?,
        );
        Some(above as f32 / below as f32)
    }
}

fn usable((x, y): (f32, f32)) -> Option<(f32, f32)> {
    let is_real = |dpi: f32| (2.0..100_000.0).contains(&dpi);
    (is_real(x) && is_real(y)).then_some((x, y))
}

/// `unit` is 2 for an inch and 3 for a centimeter.
fn in_inches((x, y): (f32, f32), unit: Option<usize>) -> Option<(f32, f32)> {
    match unit.unwrap_or(2) {
        2 => usable((x, y)),
        3 => usable((x * 2.54, y * 2.54)),
        _ => None,
    }
}

fn tiff_resolution(decoder: &mut Decoder<Cursor<&Vec<u8>>>) -> Option<(f32, f32)> {
    use tiff::decoder::ifd::Value::{Double, Float, Rational};
    let mut number = |tag| match decoder.find_tag(tag).ok().flatten()? {
        Rational(above, below) => Some(above as f32 / below as f32),
        Float(value) => Some(value),
        Double(value) => Some(value as f32),
        value => value.into_u32().ok().map(|value| value as f32),
    };
    let resolution = (number(Tag::XResolution)?, number(Tag::YResolution)?);
    let unit = decoder
        .find_tag_unsigned(Tag::ResolutionUnit)
        .ok()
        .flatten();
    in_inches(resolution, unit)
}

/// The resolution in the first list of EXIF data.
fn exif_resolution(data: &[u8]) -> Option<(f32, f32)> {
    let lists = Lists::new(data.strip_prefix(b"Exif\0\0").unwrap_or(data))?;
    let list = lists.first()?;
    let fraction = |tag: Tag| lists.fraction(list, tag.to_u16());
    let resolution = (fraction(Tag::XResolution)?, fraction(Tag::YResolution)?);
    let unit = lists.entry(list, Tag::ResolutionUnit.to_u16());
    in_inches(
        resolution,
        unit.and_then(|entry| lists.number(entry + 8, 2)),
    )
}

fn png_resolution(data: &[u8]) -> Option<(f32, f32)> {
    let mut at = 8;
    loop {
        let length = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = data.get(at + 4..at + 8)?;
        let content = data.get(at + 8..(at + 8).checked_add(length)?)?;
        match (kind, content) {
            (b"pHYs", [x @ .., 1]) if length == 9 => {
                let (x, y) = x.split_at(4);
                let dpi = |value: &[u8]| {
                    let value = value
                        .iter()
                        .fold(0_u32, |sum, byte| sum << 8 | u32::from(*byte));
                    value as f32 * 0.0254
                };
                return usable((dpi(x), dpi(y)));
            }
            (b"pHYs" | b"IDAT" | b"IEND", _) => return None,
            _ => at += 12 + length,
        }
    }
}

fn bmp_resolution(data: &[u8]) -> Option<(f32, f32)> {
    let dpi = |at: usize| {
        let value = i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?);
        Some(value as f32 * 0.0254)
    };
    usable((dpi(38)?, dpi(42)?))
}

/// The parts of a JPEG file before its pixels: their marks and contents.
fn jpeg_parts(data: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut at = 2;
    std::iter::from_fn(move || {
        while data.get(at) == Some(&0xff) && data.get(at + 1) == Some(&0xff) {
            at += 1;
        }
        let [0xff, mark, high, low] = *data.get(at..at + 4)? else {
            return None;
        };
        // The pixels begin.
        if mark == 0xda {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([high, low]));
        let content = data.get(at + 4..at + 2 + length)?;
        at += 2 + length;
        Some((mark, content))
    })
}

fn jpeg_resolution(data: &[u8]) -> Option<(f32, f32)> {
    let (_, content) = jpeg_parts(data).find(|(mark, _)| *mark == 0xe0)?;
    let [b'J', b'F', b'I', b'F', 0, _, _, unit, x1, x2, y1, y2, ..] = *content else {
        return None;
    };
    let x = f32::from(u16::from_be_bytes([x1, x2]));
    let y = f32::from(u16::from_be_bytes([y1, y2]));
    // The numbers of the units are one less than in TIFF files.
    in_inches((x, y), Some(usize::from(unit) + 1))
}

/// More than 8 bits for each color, or several pictures of different sizes that
/// belong together.
fn is_rare_jpeg(data: &[u8]) -> bool {
    jpeg_parts(data).any(|(mark, content)| match mark {
        0xc0..=0xc3 | 0xc9..=0xcb => content.first().is_some_and(|&bits| bits != 8),
        0xc5..=0xc7 | 0xcd..=0xcf => true,
        _ => false,
    })
}

/// Nothing if a PDF cannot have the bytes of this file as they are.
fn jpeg_head(data: &[u8]) -> Option<Jpeg> {
    let mut is_inverted = false;
    let mut size = None;
    for (mark, content) in jpeg_parts(data) {
        match (mark, content) {
            // Simple, extended and progressive pictures.
            (0xc0..=0xc2, [8, y1, y2, x1, x2, channels @ (1 | 3 | 4), ..]) => {
                let side = |high, low| u32::from(u16::from_be_bytes([high, low]));
                size = Some((side(*x1, *x2), side(*y1, *y2), *channels));
            }
            (0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf, _) => return None,
            (0xee, content) => is_inverted |= content.starts_with(b"Adobe"),
            _ => {}
        }
    }
    let (width, height, channels) = size?;
    (width > 0 && height > 0).then_some(Jpeg {
        width,
        height,
        channels,
        is_inverted: is_inverted && channels == 4,
        upright: upright(Orientation::NoTransforms),
    })
}

#[cfg(test)]
mod tests {
    use tiff::encoder::{TiffEncoder, colortype};

    use super::*;

    const RULES: Rules = Rules {
        pixels: None,
        dpi: None,
        dpi_wins: false,
    };

    fn error(data: &[u8]) -> Error {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), data).unwrap();
        let frame = PictureFile::open(file.path()).and_then(|file| file.frame(0, &RULES));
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
        let planes = with_entry(tiff(), Tag::PlanarConfiguration, 2);
        let planes = with_entry(planes, Tag::RowsPerStrip, 3);
        let mut bmp = encoded(ImageFormat::Bmp);
        // The compression, which stands for a JPEG inside.
        bmp[30] = 4;
        let mut large = tiff();
        large[..4].copy_from_slice(b"II+\0");
        let files = [
            (compressed(3), "its compression is fax group 3"),
            (compressed(6), "an old kind of JPEG"),
            (compressed(34661), "JBIG"),
            (compressed(34712), "JPEG 2000"),
            (compressed(34887), "LERC"),
            (compressed(34925), "LZMA"),
            (compressed(50000), "Zstandard"),
            (compressed(50001), "WebP"),
            (compressed(60000), "the number 60000"),
            (
                with_entry(tiff(), Tag::PhotometricInterpretation, 8),
                "CIELab",
            ),
            (planes, "each of its colors is stored alone"),
            (large, "its format is not known"),
            (bmp, "JPEG compression"),
            (jpeg_with(|head| head[4] = 12), "a rare kind"),
            (jpeg_with(|head| head[1] = 0xc5), "a rare kind"),
            (jpeg_with(|head| head[1] = 0xc9), "a rare kind"),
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

    #[test]
    fn all_orientations_lead_to_the_same_upright_picture() {
        // One dark pixel at the top left of the upright picture.
        for value in 1..=8 {
            let orientation = Orientation::from_exif(value).unwrap();
            let mut image = GrayImage::from_pixel(2, 2, image::Luma([255]));
            let [a, b, c, d, e, f] = upright(orientation);
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                // The middle of the stored pixel, from the bottom left corner.
                let (u, v) = (0.25 + 0.5 * x as f32, 0.75 - 0.5 * y as f32);
                let (left, up) = (a * u + c * v + e, b * u + d * v + f);
                if left < 0.5 && up > 0.5 {
                    image.put_pixel(x, y, image::Luma([0]));
                }
            }
            let mut image = DynamicImage::from(image);
            image.apply_orientation(orientation);
            let dark: Vec<_> = image.into_luma8().into_raw();
            assert_eq!(dark, [0, 255, 255, 255], "{value}");
        }
    }
}
