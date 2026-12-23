//! Pictures as streams of a PDF.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;

use fax::encoder::Encoder;
use fax::{Color, VecWriter};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::GrayImage;

use super::picture::{Picture, Pixels};
use super::picture_file::Jpeg;
use crate::error::{Error, Result};
use crate::pdf::{Data, Dictionary, Object, Stream, compressed};

/// How much a picture may lose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    None,
    /// The picture was drawn, or it already lost something.
    Small,
    /// The settings ask for small files.
    Visible,
}

/// The pictures of a document. The pages of a scan do not fit into the memory
/// together, and one file for each of them would be too many open files.
pub struct Pictures {
    file: Rc<File>,
    end: Cell<u64>,
}

impl Pictures {
    /// The file has no name, so it is gone with this process.
    pub fn new(folder: &Path) -> io::Result<Self> {
        Ok(Self {
            file: Rc::new(tempfile::tempfile_in(folder)?),
            end: Cell::new(0),
        })
    }

    /// Writes at the end. What a former call left there does not count.
    fn write(
        &self,
        write: impl FnOnce(&mut BufWriter<&File>) -> io::Result<()>,
    ) -> io::Result<Data> {
        let start = self.end.get();
        let mut file = &*self.file;
        file.seek(SeekFrom::Start(start))?;
        let mut target = BufWriter::new(file);
        write(&mut target)?;
        target.flush()?;
        drop(target);
        Ok(Data::Part {
            file: Rc::clone(&self.file),
            start,
            length: file.stream_position()? - start,
        })
    }

    /// The next picture comes after this one.
    fn keep(&self, data: &Data) {
        self.end.set(self.end.get() + data.length());
    }
}

/// A picture for a page. The color profile is a stream of its own, because
/// each picture refers to it.
pub struct Encoded {
    pub image: Stream,
    pub profile: Option<Stream>,
}

/// Black and white uses fax compression. Other pictures use JPEG, unless they
/// are smaller without loss.
pub fn encode(
    pictures: &Pictures,
    picture: &Picture,
    loss: Loss,
    profile: Option<&[u8]>,
) -> Result<Encoded> {
    let (width, height) = (picture.width(), picture.height());
    let mut entries = image_entries(width, height);
    if picture.is_black_and_white()
        && let Pixels::Gray(image) = &picture.pixels
    {
        entries.set("ColorSpace", Object::name("DeviceGray"));
        entries.set("BitsPerComponent", 1);
        entries.set("Filter", Object::name("CCITTFaxDecode"));
        let parameters = Dictionary::new()
            .with("K", -1)
            .with("Columns", i64::from(width))
            .with("Rows", i64::from(height));
        entries.set("DecodeParms", parameters);
        return Ok(Encoded {
            image: Stream {
                dictionary: entries,
                data: Data::Bytes(fax(image)),
            },
            profile: None,
        });
    }
    let (raw, channels, space, kind) = match &picture.pixels {
        Pixels::Gray(image) => {
            let kind = image::ExtendedColorType::L8;
            (image.as_raw(), 1, "DeviceGray", kind)
        }
        Pixels::Rgb(image) => {
            let kind = image::ExtendedColorType::Rgb8;
            (image.as_raw(), 3, "DeviceRGB", kind)
        }
    };
    let line = width as usize * channels;
    let mut data = pictures.write(|file| compress(file, raw, line))?;
    let quality = match loss {
        Loss::None => None,
        Loss::Small => Some(85),
        Loss::Visible => Some(60),
    };
    let mut is_jpeg = false;
    if let Some(quality) = quality {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality)
            .encode(raw, width, height, kind)
            .map_err(|error| Error::answer("the JPEG writer", error))?;
        is_jpeg = (jpeg.len() as u64) < data.length();
        if is_jpeg {
            data = pictures.write(|file| file.write_all(&jpeg))?;
        }
    }
    pictures.keep(&data);
    if is_jpeg {
        entries.set("Filter", Object::name("DCTDecode"));
    } else {
        entries.set("Filter", Object::name("FlateDecode"));
        let parameters = Dictionary::new()
            .with("Predictor", 15)
            .with("Colors", channels as i64)
            .with("Columns", i64::from(width));
        entries.set("DecodeParms", parameters);
    }
    let profile = profile
        .map(|data| profile_stream(data, channels))
        .transpose()?;
    if profile.is_none() {
        entries.set("ColorSpace", Object::name(space));
    }
    Ok(Encoded {
        image: Stream {
            dictionary: entries,
            data,
        },
        profile,
    })
}

/// The bytes of a JPEG file as a stream.
pub fn from_jpeg(jpeg: &Jpeg, data: &[u8], profile: Option<&[u8]>) -> Result<Encoded> {
    let mut entries = image_entries(jpeg.width, jpeg.height);
    entries.set("Filter", Object::name("DCTDecode"));
    if jpeg.is_inverted {
        let turned: Vec<Object> = [1, 0].repeat(4).into_iter().map(Object::from).collect();
        entries.set("Decode", turned);
    }
    let channels = usize::from(jpeg.channels);
    let profile = profile
        .map(|data| profile_stream(data, channels))
        .transpose()?;
    if profile.is_none() {
        let space = if channels == 1 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
        entries.set("ColorSpace", Object::name(space));
    }
    Ok(Encoded {
        image: Stream {
            dictionary: entries,
            data: Data::Bytes(data.to_vec()),
        },
        profile,
    })
}

fn image_entries(width: u32, height: u32) -> Dictionary {
    Dictionary::new()
        .with("Type", Object::name("XObject"))
        .with("Subtype", Object::name("Image"))
        .with("Width", i64::from(width))
        .with("Height", i64::from(height))
        .with("BitsPerComponent", 8)
}

fn profile_stream(data: &[u8], channels: usize) -> Result<Stream> {
    let entries = Dictionary::new().with("N", channels as i64);
    Ok(compressed(entries, data)?)
}

/// Each line holds the difference to the line above, which compresses better.
fn compress(file: &mut impl Write, raw: &[u8], line: usize) -> io::Result<()> {
    const UP: u8 = 2;
    let mut encoder = ZlibEncoder::new(file, Compression::default());
    let mut above = vec![0; line];
    let mut difference = vec![UP; line + 1];
    for current in raw.chunks_exact(line) {
        for ((result, now), before) in difference[1..].iter_mut().zip(current).zip(&above) {
            *result = now.wrapping_sub(*before);
        }
        encoder.write_all(&difference)?;
        above.copy_from_slice(current);
    }
    encoder.finish()?;
    Ok(())
}

fn fax(image: &GrayImage) -> Vec<u8> {
    let mut encoder = Encoder::new(VecWriter::new());
    for line in image.as_raw().chunks_exact(image.width() as usize) {
        let colors = line.iter().map(|pixel| {
            if *pixel < 128 {
                Color::Black
            } else {
                Color::White
            }
        });
        let Ok(()) = encoder.encode_line(colors, image.width());
    }
    let Ok(writer) = encoder.finish();
    writer.finish()
}
