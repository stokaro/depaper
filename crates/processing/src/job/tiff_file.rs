//! The lists of entries in a TIFF file, and one frame of it for the crate
//! `tiff`.
//!
//! The crate does not know all kinds of files that people have. So it never
//! sees the file itself: [`FrameFile`] is a new file with the one frame, which
//! has the same pixels in a form that the crate reads. Only the list of the
//! frame is in memory. The pixels are unpacked while the crate reads them, so a
//! small file cannot fill the memory.

use std::cell::Cell;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::rc::Rc;

use lzma_rust2::XzReader;
use ruzstd::decoding::StreamingDecoder;
use tiff::tags::{PhotometricInterpretation, Tag};
use weezl::{BitOrder, LzwStatus, decode};

use super::fax::{Damage, Fax, Lines};
use super::picture_file::{not_supported, unreadable};
use crate::error::Result;

const MOST_FRAMES: usize = 10_000;
/// A list of the old form cannot have more.
const MOST_ENTRIES: usize = u16::MAX as usize;
/// The places of the pixels, the palette and the color profile of a frame.
const MOST_VALUES: usize = 64 << 20;
/// What a decoder may keep to repeat it. Zstandard needs this much at its
/// highest level, and LZMA half of it.
const WINDOW: usize = 128 << 20;

const BYTES: usize = 1;
const SHORT: usize = 3;
const LONG: usize = 4;
const LONG8: usize = 16;

/// Four colors and some more, such as the transparency. A row of pixels has to
/// fit into the memory.
const MOST_SAMPLES: usize = 8;

/// How the pixels of a frame are packed.
#[derive(Clone, Copy, PartialEq)]
enum Packing {
    Fax(Lines),
    Lzw,
    Lzma,
    Zstandard,
    /// The crate `tiff` unpacks it, or refuses it.
    Other,
}

/// The lists of entries in a TIFF file. EXIF data has the same form.
pub struct Lists<'a> {
    data: &'a [u8],
    is_little: bool,
    /// Whether places have 8 bytes in place of 4.
    is_big: bool,
}

/// One entry of a list, with the place of its values.
#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    kind: usize,
    count: usize,
    place: usize,
}

impl<'a> Lists<'a> {
    pub fn new(data: &'a [u8]) -> Option<Self> {
        let (is_little, is_big) = match data.get(..4)? {
            b"II*\0" => (true, false),
            b"MM\0*" => (false, false),
            b"II+\0" => (true, true),
            b"MM\0+" => (false, true),
            _ => return None,
        };
        let lists = Self {
            data,
            is_little,
            is_big,
        };
        // A larger file says how many bytes a place has. There is only one answer.
        (!is_big || lists.number(4, 2) == Some(8)).then_some(lists)
    }

    pub fn first(&self) -> Option<usize> {
        match self.is_big {
            true => self.number(8, 8),
            false => self.number(4, 4),
        }
    }

    /// The lists of all frames.
    pub fn frames(&self) -> Result<Vec<usize>> {
        let mut frames = Vec::new();
        let mut next = self.first();
        while let Some(list) = next.filter(|list| *list != 0) {
            // The list of the frames can run in a circle.
            if frames.len() == MOST_FRAMES {
                return Err(unreadable("the picture has too many frames"));
            }
            if self.number(list, self.size_of_count()).is_none() {
                return Err(unreadable("the list of a frame is missing"));
            }
            frames.push(list);
            // A file that ends in its last list has no next one.
            next = self.next(list);
        }
        match frames.is_empty() {
            true => Err(unreadable("it has no frame")),
            false => Ok(frames),
        }
    }

    /// The first number of an entry.
    pub fn first_number(&self, list: usize, tag: Tag) -> Option<usize> {
        self.numbers(self.find(list, tag)?)?.next()
    }

    pub fn first_fraction(&self, list: usize, tag: Tag) -> Option<f32> {
        let place = self.find(list, tag)?.place;
        let (above, below) = (
            self.number(place, 4)?,
            self.number(place.checked_add(4)?, 4)?,
        );
        Some(above as f32 / below as f32)
    }

    fn size_of_count(&self) -> usize {
        if self.is_big { 8 } else { 2 }
    }

    /// How many bytes a place has, and also the number of values.
    fn size_of_place(&self) -> usize {
        if self.is_big { 8 } else { 4 }
    }

    fn next(&self, list: usize) -> Option<usize> {
        let count = self.number(list, self.size_of_count())?;
        let entries = count.checked_mul(4 + 2 * self.size_of_place())?;
        let end = list
            .checked_add(self.size_of_count())?
            .checked_add(entries)?;
        self.number(end, self.size_of_place())
    }

    fn find(&self, list: usize, tag: Tag) -> Option<Entry> {
        self.entries(list).find(|entry| entry.tag == tag.to_u16())
    }

    /// The entries up to the end of the list, or of the file.
    fn entries(&self, list: usize) -> impl Iterator<Item = Entry> {
        let size = self.size_of_place();
        let count = self.number(list, self.size_of_count()).unwrap_or(0);
        let start = list.saturating_add(self.size_of_count());
        let entries = (0..count.min(MOST_ENTRIES)).map_while(move |index| {
            let at = start.checked_add(index * (4 + 2 * size))?;
            let (tag, kind) = (self.number(at, 2)? as u16, self.number(at + 2, 2)?);
            let count = self.number(at + 4, size)?;
            let own = at + 4 + size;
            let place = self.number(own, size)?;
            let length = size_of(kind).and_then(|bytes| bytes.checked_mul(count));
            let place = if length.is_some_and(|length| length <= size) {
                own
            } else {
                place
            };
            Some(Entry {
                tag,
                kind,
                count,
                place,
            })
        });
        entries.filter(|entry| size_of(entry.kind).is_some())
    }

    fn values(&self, entry: Entry) -> Option<&'a [u8]> {
        let length = size_of(entry.kind)?.checked_mul(entry.count)?;
        self.data.get(entry.place..entry.place.checked_add(length)?)
    }

    /// The whole numbers of an entry.
    fn numbers(&self, entry: Entry) -> Option<impl Iterator<Item = usize>> {
        let is_number = [BYTES, SHORT, LONG, 13, LONG8, 18].contains(&entry.kind);
        let values = self.values(entry).filter(|_| is_number)?;
        let values = values.chunks_exact(size_of(entry.kind)?);
        Some(values.map(|value| number(value, self.is_little)))
    }

    fn number(&self, at: usize, size: usize) -> Option<usize> {
        let bytes = self.data.get(at..at.checked_add(size)?)?;
        Some(number(bytes, self.is_little))
    }
}

fn number(bytes: &[u8], is_little: bool) -> usize {
    let add = |sum: usize, byte: &u8| (sum << 8) | usize::from(*byte);
    match is_little {
        true => bytes.iter().rev().fold(0, add),
        false => bytes.iter().fold(0, add),
    }
}

fn put(bytes: &mut Vec<u8>, number: usize, size: usize, is_little: bool) {
    let number = (number as u64).to_le_bytes();
    let number = number[..size].iter().copied();
    if is_little {
        bytes.extend(number);
    } else {
        bytes.extend(number.rev());
    }
}

/// The bytes of one value.
fn size_of(kind: usize) -> Option<usize> {
    match kind {
        BYTES | 2 | 6 | 7 => Some(1),
        SHORT | 8 => Some(2),
        LONG | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 | LONG8 | 17 | 18 => Some(8),
        _ => None,
    }
}

/// A TIFF file with one frame, in the form that the crate `tiff` reads.
pub struct FrameFile<'a> {
    /// Everything before the pixels.
    head: Vec<u8>,
    /// The strips or tiles, behind the head.
    parts: Vec<Part<'a>>,
    pixels: PixelForm,
    open: Option<Open<'a>>,
    at: u64,
    /// The numbers of the pixels are places in the palette, and the file says
    /// that they are shades of gray.
    pub is_palette: bool,
    /// The lines of a fax that could not be read until now.
    pub damage: Rc<Cell<Damage>>,
}

struct Part<'a> {
    packed: &'a [u8],
    start: u64,
    size: u64,
    rows: u32,
}

#[derive(Clone, Copy)]
struct PixelForm {
    packing: Packing,
    /// The first pixel is in the lowest bit of a byte.
    is_reversed: bool,
    width: u32,
}

/// The part that the crate reads at the moment.
struct Open<'a> {
    part: usize,
    at: u64,
    pixels: Box<dyn Read + 'a>,
}

impl<'a> FrameFile<'a> {
    /// If each color is stored alone, `plane` can choose one. It is a picture in
    /// shades of gray then.
    pub fn new(lists: &Lists<'a>, list: usize, plane: Option<usize>) -> Result<Self> {
        let first = |tag| lists.first_number(list, tag);
        let side = |tag| first(tag).and_then(|side| u32::try_from(side).ok());
        let size = side(Tag::ImageWidth).zip(side(Tag::ImageLength));
        let (width, height) = size.ok_or_else(|| unreadable("its size is missing"))?;
        let compression = first(Tag::Compression).unwrap_or(1);
        let packing = match compression {
            2 => Packing::Fax(Lines::Aligned(8)),
            32771 => Packing::Fax(Lines::Aligned(16)),
            3 => Packing::Fax(Lines::Marked {
                is_two_dimensional: first(Tag::Unknown(292)).unwrap_or(0) & 1 == 1,
            }),
            5 => Packing::Lzw,
            34925 => Packing::Lzma,
            50000 => Packing::Zstandard,
            _ => Packing::Other,
        };
        let is_fax = matches!(packing, Packing::Fax(_));
        let bits = first(Tag::BitsPerSample).unwrap_or(1);
        let samples = first(Tag::SamplesPerPixel).unwrap_or(1);
        if samples > MOST_SAMPLES {
            return Err(not_supported(format!(
                "it has {samples} values for each pixel"
            )));
        }
        if is_fax && (bits, samples) != (1, 1) {
            return Err(not_supported("it is a fax with colors"));
        }
        // The marks of a JPEG file have their own order.
        let is_reversed = first(Tag::FillOrder) == Some(2) && compression != 7;
        let is_tiled = first(Tag::StripOffsets).is_none() && first(Tag::TileOffsets).is_some();
        let (offsets, counts) = match is_tiled {
            true => (Tag::TileOffsets, Tag::TileByteCounts),
            false => (Tag::StripOffsets, Tag::StripByteCounts),
        };
        // The places are twice in the memory.
        let is_short = |entry: &Entry| entry.count <= MOST_VALUES / 16;
        let numbers = |tag| lists.numbers(lists.find(list, tag).filter(is_short)?);
        let no_pixels = || unreadable("the places of its pixels are missing");
        let count = lists.find(list, offsets).map_or(0, |entry| entry.count);
        let (skipped, count) = match plane {
            Some(plane) => (count / samples.max(1) * plane, count / samples.max(1)),
            None => (0, count),
        };
        let places = numbers(offsets).ok_or_else(no_pixels)?;
        let places = places.skip(skipped).take(count);
        let mut lengths = numbers(counts).into_iter().flatten().skip(skipped);
        let whole = match is_tiled {
            true => (side(Tag::TileWidth), side(Tag::TileLength)),
            false => (
                Some(width),
                Some(side(Tag::RowsPerStrip).unwrap_or(height).min(height)),
            ),
        };
        let (Some(width), Some(rows)) = whole else {
            return Err(unreadable("the size of its parts is missing"));
        };
        let is_planar = first(Tag::PlanarConfiguration) == Some(2);
        let in_line = if is_planar { 1 } else { samples };
        let line = (width as usize).checked_mul(bits.saturating_mul(in_line));
        let line = line.map(|bits| bits.div_ceil(8) as u64);
        let line = line.ok_or_else(|| unreadable("its lines are too long"))?;

        let mut start = 0_u64;
        let mut parts = Vec::new();
        let mut sizes = Vec::new();
        for (index, place) in places.enumerate() {
            // The last strip of each color can have fewer lines.
            let rows = match is_tiled || rows == 0 {
                true => rows,
                false => {
                    let above = index % height.div_ceil(rows) as usize * rows as usize;
                    rows.min(height - above as u32)
                }
            };
            let rest = lists.data.get(place..).unwrap_or_default();
            let length = lengths.next().filter(|length| *length > 0);
            let length = length.unwrap_or(rest.len());
            sizes.push(length);
            // Some programs write a length that is too small. It does not matter
            // to the crate if the pixels are not packed.
            let packed = match packing {
                Packing::Other => rest,
                _ => rest.get(..length).unwrap_or(rest),
            };
            let size = match packing {
                Packing::Other => packed.len() as u64,
                _ => line.saturating_mul(rows.into()),
            };
            parts.push(Part {
                packed,
                start,
                size,
                rows,
            });
            // No part ends where the next one starts, so each place is clear.
            let next = size.checked_add(1).and_then(|size| start.checked_add(size));
            start = next.ok_or_else(|| unreadable("its parts are too large"))?;
        }

        let gray = PhotometricInterpretation::BlackIsZero.to_u16().into();
        let colors = first(Tag::PhotometricInterpretation);
        // A fax without this entry has black letters.
        let colors = colors.or_else(|| is_fax.then_some(0));
        let is_palette = colors == Some(PhotometricInterpretation::RGBPalette.to_u16().into());
        // v3.6.3 takes the values as they are, whatever this entry says.
        let is_signed = first(Tag::SampleFormat) == Some(2);
        let has_no_sign = is_signed && (bits, samples, colors) == (8, 1, Some(gray));
        let mut head = Head::new(lists.is_little);
        for tag in [
            Tag::ImageWidth,
            Tag::ImageLength,
            Tag::Orientation,
            Tag::RowsPerStrip,
            Tag::XResolution,
            Tag::YResolution,
            Tag::ResolutionUnit,
            Tag::TileWidth,
            Tag::TileLength,
            Tag::JPEGTables,
        ] {
            head.copy(lists, list, tag)?;
        }
        if !is_fax {
            head.copy(lists, list, Tag::Predictor)?;
        }
        let colors = if plane.is_some() {
            head.add(Tag::BitsPerSample, bits);
            Some(gray)
        } else {
            for tag in [
                Tag::BitsPerSample,
                Tag::SamplesPerPixel,
                Tag::PlanarConfiguration,
                Tag::ColorMap,
                Tag::ExtraSamples,
                Tag::ChromaSubsampling,
                Tag::IccProfile,
            ] {
                head.copy(lists, list, tag)?;
            }
            colors
        };
        if !has_no_sign {
            head.copy(lists, list, Tag::SampleFormat)?;
        }
        let is_known = packing != Packing::Other;
        head.add(Tag::Compression, if is_known { 1 } else { compression });
        if let Some(colors) = colors {
            let colors = if is_palette { gray } else { colors };
            head.add(Tag::PhotometricInterpretation, colors);
        }
        if is_known {
            sizes = parts.iter().map(|part| part.size as usize).collect();
        }
        let head = head.finish(offsets, &parts, (counts, &sizes))?;
        Ok(Self {
            head,
            parts,
            pixels: PixelForm {
                packing,
                is_reversed,
                width,
            },
            open: None,
            at: 0,
            is_palette,
            damage: Rc::default(),
        })
    }
}

impl PixelForm {
    fn open<'a>(
        self,
        part: &Part<'a>,
        damage: &Rc<Cell<Damage>>,
    ) -> io::Result<Box<dyn Read + 'a>> {
        let bytes = Bytes {
            data: part.packed,
            is_reversed: self.is_reversed,
        };
        Ok(match self.packing {
            Packing::Fax(lines) => Box::new(Fax::new(
                part.packed,
                self.is_reversed,
                lines,
                (self.width, part.rows),
                damage.clone(),
            )),
            Packing::Lzw => {
                use decode::Configuration;
                let mut packed = BufReader::new(bytes);
                // The first code clears the table. Programs from the time
                // before TIFF 6.0 wrote it with the lowest bit first.
                let is_old = matches!(packed.fill_buf()?, [0, second, ..] if second & 1 == 1);
                let form = match is_old {
                    true => Configuration::new(BitOrder::Lsb, 8),
                    false => Configuration::with_tiff_size_switch(BitOrder::Msb, 8),
                };
                // Some strips have no mark at their end, and something else
                // behind them. The size of the picture says where they end.
                let decoder = form.with_yield_on_full_buffer(true).build();
                Box::new(Lzw { packed, decoder })
            }
            Packing::Lzma => Box::new(XzReader::new_mem_limit(bytes, false, (WINDOW >> 10) as u32)),
            Packing::Zstandard => {
                let decoder = StreamingDecoder::new_with_max_window_size(bytes, WINDOW as u64);
                Box::new(decoder.map_err(io::Error::other)?)
            }
            Packing::Other => Box::new(bytes),
        })
    }
}

impl Read for FrameFile<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let head = self.head.len() as u64;
        let count = if self.at < head {
            (&self.head[self.at as usize..]).read(buffer)?
        } else {
            let at = self.at - head;
            let index = self.parts.partition_point(|part| part.start <= at);
            let Some(index) = index.checked_sub(1) else {
                return Ok(0);
            };
            let part = &self.parts[index];
            let left = (part.start + part.size).saturating_sub(at);
            let limit = buffer
                .len()
                .min(usize::try_from(left).unwrap_or(usize::MAX));
            let open = match self.open.take() {
                Some(open) if (open.part, open.at) == (index, at) => open,
                _ if at == part.start => Open {
                    part: index,
                    at,
                    pixels: self.pixels.open(part, &self.damage)?,
                },
                // The crate always reads a part from its start.
                _ => return Err(ErrorKind::Unsupported.into()),
            };
            let open = self.open.insert(open);
            let count = open.pixels.read(&mut buffer[..limit])?;
            open.at += count as u64;
            count
        };
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for FrameFile<'_> {
    fn seek(&mut self, place: SeekFrom) -> io::Result<u64> {
        let place = match place {
            SeekFrom::Start(place) => Some(place),
            SeekFrom::Current(distance) => self.at.checked_add_signed(distance),
            SeekFrom::End(_) => None,
        };
        self.at = place.ok_or(ErrorKind::Unsupported)?;
        Ok(self.at)
    }
}

struct Bytes<'a> {
    data: &'a [u8],
    is_reversed: bool,
}

impl Read for Bytes<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.data.read(buffer)?;
        if self.is_reversed {
            for byte in &mut buffer[..count] {
                *byte = byte.reverse_bits();
            }
        }
        Ok(count)
    }
}

/// The crate `tiff` can unpack LZW too, but it loses the last bytes of some
/// tiles and calls the file damaged.
struct Lzw<'a> {
    packed: BufReader<Bytes<'a>>,
    decoder: decode::Decoder,
}

impl Read for Lzw<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut had_no_progress = false;
        loop {
            let step = self.decoder.decode_bytes(self.packed.fill_buf()?, buffer);
            self.packed.consume(step.consumed_in);
            let status = step
                .status
                .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
            // The decoder also says `NoProgress` when it gives its last bytes,
            // and when it keeps a word for the next call because the buffer is
            // too small. Only the second time in a row is the end.
            let is_end = match status {
                LzwStatus::Ok => false,
                LzwStatus::NoProgress => had_no_progress,
                LzwStatus::Done => true,
            };
            if step.consumed_out > 0 || is_end {
                return Ok(step.consumed_out);
            }
            had_no_progress = matches!(status, LzwStatus::NoProgress);
        }
    }
}

/// The beginning of a BigTIFF file: its one list, and the values behind it.
struct Head {
    is_little: bool,
    entries: Vec<(u16, usize, usize, Vec<u8>)>,
    size: usize,
}

impl Head {
    fn new(is_little: bool) -> Self {
        Self {
            is_little,
            entries: Vec::new(),
            size: 0,
        }
    }

    fn copy(&mut self, lists: &Lists, list: usize, tag: Tag) -> Result<()> {
        let entry = lists.find(list, tag);
        // An entry whose values are missing is as good as no entry.
        let Some((entry, values)) = entry.and_then(|entry| Some((entry, lists.values(entry)?)))
        else {
            return Ok(());
        };
        self.reserve(values.len())?;
        let Entry {
            tag, kind, count, ..
        } = entry;
        self.entries.push((tag, kind, count, values.to_vec()));
        Ok(())
    }

    fn reserve(&mut self, size: usize) -> Result<()> {
        self.size += size;
        match self.size > MOST_VALUES {
            true => Err(unreadable("the description of its pixels is too large")),
            false => Ok(()),
        }
    }

    fn add(&mut self, tag: Tag, number: usize) {
        let mut value = Vec::new();
        put(&mut value, number, 2, self.is_little);
        self.entries.push((tag.to_u16(), SHORT, 1, value));
    }

    /// The bytes of the head, with the places of the parts behind it.
    fn finish(
        mut self,
        offsets: Tag,
        parts: &[Part],
        (counts, sizes): (Tag, &[usize]),
    ) -> Result<Vec<u8>> {
        let is_little = self.is_little;
        self.reserve(parts.len().saturating_mul(16))?;
        let list = |tag: Tag, numbers: &mut dyn Iterator<Item = usize>| {
            let mut values = Vec::new();
            for number in numbers {
                put(&mut values, number, 8, is_little);
            }
            (tag.to_u16(), LONG8, values.len() / 8, values)
        };
        self.entries.push(list(counts, &mut sizes.iter().copied()));
        // The start of the pixels depends on the size of this list too.
        let is_behind = |length: usize| length > 8;
        let own = parts.len() * 8;
        let behind = self.entries.iter().map(|(.., values)| values.len());
        let behind: usize = behind
            .chain([own])
            .filter(|length| is_behind(*length))
            .sum();
        let mut place = 16 + 8 + (self.entries.len() + 1) * 20 + 8;
        let start = place + behind;
        let mut places = parts.iter().map(|part| start + part.start as usize);
        self.entries.push(list(offsets, &mut places));
        self.entries.sort_by_key(|(tag, ..)| *tag);

        let mut head = Vec::with_capacity(start);
        head.extend(if is_little { b"II+\0" } else { b"MM\0+" });
        for (number, size) in [(8, 2), (0, 2), (16, 8), (self.entries.len(), 8)] {
            put(&mut head, number, size, is_little);
        }
        for (tag, kind, count, values) in &self.entries {
            put(&mut head, usize::from(*tag), 2, is_little);
            put(&mut head, *kind, 2, is_little);
            put(&mut head, *count, 8, is_little);
            if is_behind(values.len()) {
                put(&mut head, place, 8, is_little);
                place += values.len();
            } else {
                head.extend(values);
                head.resize(head.len() + 8 - values.len(), 0);
            }
        }
        put(&mut head, 0, 8, is_little);
        for (.., values) in self
            .entries
            .iter()
            .filter(|(.., values)| is_behind(values.len()))
        {
            head.extend(values);
        }
        Ok(head)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tiff::encoder::{TiffEncoder, colortype};

    use super::super::picture::Pixels;
    use super::super::picture_file::{PictureFile, Rules};
    use super::*;

    const RULES: Rules = Rules {
        pixels: None,
        dpi: None,
        dpi_wins: false,
    };

    fn read(data: &[u8]) -> Result<(Vec<u8>, f32, Vec<String>)> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), data).unwrap();
        let frame = PictureFile::open(file.path())?.frame(0, &RULES)?;
        let pixels = match frame.picture.pixels {
            Pixels::Gray(image) => image.into_raw(),
            Pixels::Rgb(image) => image.into_raw(),
        };
        Ok((pixels, frame.picture.dpi, frame.notes))
    }

    fn sample(name: &str) -> Vec<u8> {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../test-documents/files/tiff");
        std::fs::read(folder.join(format!("{name}.tif"))).unwrap()
    }

    /// The files of `tiffcp` show the same as the plain ones.
    #[test]
    fn each_kind_of_file_shows_the_same_picture() {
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
            let plain_picture = read(&sample(plain)).unwrap();
            assert!(plain_picture.0.iter().any(|value| *value != 255), "{plain}");
            for name in names {
                let picture = read(&sample(&format!("{plain}-{name}"))).unwrap();
                assert!(picture == plain_picture, "{plain}-{name}");
            }
        }
    }

    struct Entries(Vec<(u16, u32)>);

    /// A little file with one strip.
    fn file(width: u32, height: u32, Entries(more): Entries, strip: &[u8]) -> Vec<u8> {
        let mut entries = vec![(256, width), (257, height)];
        // Tiles have other entries for the places.
        if more.iter().all(|(tag, _)| *tag != 324) {
            entries.extend([(273, 8), (279, strip.len() as u32)]);
        }
        entries.retain(|(tag, _)| more.iter().all(|(other, _)| other != tag));
        entries.extend(more);
        entries.sort();
        let mut file = b"II*\0".to_vec();
        file.extend((8 + strip.len() as u32).to_le_bytes());
        file.extend(strip);
        file.extend((entries.len() as u16).to_le_bytes());
        for (tag, value) in entries {
            file.extend(tag.to_le_bytes());
            file.extend([4, 0, 1, 0, 0, 0]);
            file.extend(value.to_le_bytes());
        }
        file
    }

    /// The last list of the file ends where the place of the next one would be.
    #[test]
    fn a_file_can_end_with_its_last_entry() {
        let gray = || Entries(vec![(258, 8), (262, 1)]);
        let (pixels, ..) = read(&file(2, 1, gray(), &[7, 9])).unwrap();
        assert_eq!(pixels, [7, 9]);
        // The place of the strip is needed.
        let mut short = file(2, 1, gray(), &[7, 9]);
        short.truncate(short.len() - 24);
        assert!(matches!(read(&short), Err(error) if error.to_string().contains("places")));
    }

    #[test]
    fn the_sign_of_gray_values_has_no_effect() {
        let signed = Entries(vec![(258, 8), (262, 1), (339, 2)]);
        let (pixels, ..) = read(&file(4, 1, signed, &[0, 100, 200, 255])).unwrap();
        assert_eq!(pixels, [0, 100, 200, 255]);
    }

    /// Without the number of its bytes, a strip goes on until the end of the file.
    #[test]
    fn a_strip_without_a_length_can_be_read() {
        let entries = Entries(vec![(258, 8), (262, 1), (279, 0)]);
        assert_eq!(read(&file(2, 1, entries, &[7, 9])).unwrap().0, [7, 9]);
    }

    #[test]
    fn a_circle_of_frames_ends() {
        let gray = Entries(vec![(258, 8), (262, 1)]);
        let mut circle = file(2, 1, gray, &[7, 9]);
        circle.extend(10_u32.to_le_bytes());
        let error = read(&circle).unwrap_err();
        assert!(error.to_string().contains("too many frames"), "{error}");
    }

    /// The last tile of a row is wider than the picture.
    #[test]
    fn a_tile_with_lzw_can_have_any_width_of_the_picture() {
        use weezl::encode::Encoder;
        const SIDE: u32 = 64;
        let mut failures = Vec::new();
        for bits in [1, 8] {
            let line = (SIDE * bits / 8) as usize;
            let mut state = 1_u32;
            let tile: Vec<_> = (0..line * SIDE as usize)
                .map(|at| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    // Some lines repeat, and some do not.
                    let is_noise = at / line % 8 < 3;
                    if is_noise { (state >> 16) as u8 } else { 0xf0 }
                })
                .collect();
            let mut encoder = Encoder::with_tiff_size_switch(BitOrder::Msb, 8);
            let packed = encoder.encode(&tile).unwrap();
            for width in 1..=SIDE {
                let picture = |compression, strip: &[u8]| {
                    let entries = [
                        (258, bits),
                        (259, compression),
                        (262, 1),
                        (322, SIDE),
                        (323, SIDE),
                        (324, 8),
                        (325, strip.len() as u32),
                    ];
                    read(&file(width, SIDE, Entries(entries.into()), strip))
                };
                let plain = picture(1, &tile).unwrap();
                if picture(5, &packed).ok() != Some(plain) {
                    failures.push((bits, width));
                }
            }
        }
        assert_eq!(failures, []);
    }

    #[test]
    fn lzw_can_have_the_lowest_bit_first() {
        let pixels: Vec<_> = (0..64 * 200_u32)
            .map(|at| (at * at / 97 % 251) as u8)
            .collect();
        let mut encoder = weezl::encode::Encoder::new(BitOrder::Lsb, 8);
        let packed = encoder.encode(&pixels).unwrap();
        let entries = Entries(vec![(258, 8), (259, 5), (262, 1)]);
        let (found, ..) = read(&file(64, 200, entries, &packed)).unwrap();
        assert!(found == pixels);
    }

    #[test]
    fn a_strip_with_lzw_needs_no_mark_at_its_end() {
        let pixels: Vec<_> = (0..200).map(|at| (at % 7 * 30) as u8).collect();
        let mut encoder = weezl::encode::Encoder::with_tiff_size_switch(BitOrder::Msb, 8);
        let mut packed = encoder.encode(&pixels).unwrap();
        // The mark is in the last two bytes.
        packed.truncate(packed.len() - 2);
        packed.extend([0xff; 40]);
        let gray = |height| {
            let entries = Entries(vec![(258, 8), (259, 5), (262, 1)]);
            read(&file(20, height, entries, &packed))
        };
        // The end of the last line can be in the bytes that are gone.
        let (found, ..) = gray(9).unwrap();
        assert_eq!(found, pixels[..180]);
        // The strip has fewer lines than the picture.
        assert!(gray(500).is_err());
    }

    #[test]
    fn a_small_file_that_says_that_it_is_large_is_an_error() {
        let start = std::time::Instant::now();
        for compression in [1, 2, 3, 4, 5, 8, 32771, 32773, 34925, 50000] {
            for strip in [&[][..], &[0; 900], &[0xff; 900], b"\xfd7zXZ\0\0\x04"] {
                let entries = Entries(vec![(259, compression), (262, 0)]);
                let error = read(&file(5_000, 8_000, entries, strip));
                assert!(error.is_err(), "{compression}: {strip:?}");
            }
        }
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }

    #[test]
    fn sizes_that_do_not_fit_are_errors() {
        const MOST: u32 = u32::MAX;
        for (width, height, more) in [
            (MOST, MOST, vec![]),
            (MOST, 1, vec![(258, MOST)]),
            (1, 1, vec![(277, MOST), (258, MOST)]),
            (0, 0, vec![]),
            (8, 8, vec![(278, 0)]),
            (8, 8, vec![(322, MOST), (323, MOST), (324, 8), (325, 1)]),
            (8, 8, vec![(284, 2), (277, 3)]),
        ] {
            for compression in [1, 3, 5, 34925, 50000] {
                let more = more.iter().copied().chain([(259, compression), (262, 1)]);
                let data = file(width, height, Entries(more.collect()), &[0x55; 40]);
                assert!(read(&data).is_err(), "{width} x {height}, {compression}");
            }
        }
    }

    /// No change of a file makes the program stop or run for a long time.
    #[test]
    fn changed_files_end_with_a_picture_or_an_error() {
        let mut state = 1_u32;
        let mut random = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % below
        };
        for name in [
            "lines-fax-1d",
            "lines-fax-2d-reversed",
            "colors-lzma",
            "colors-zstd",
            "colors-planes-tiles",
            "colors-big",
        ] {
            let good = sample(name);
            for _ in 0..200 {
                let mut data = good.clone();
                for _ in 0..=random(4) {
                    let at = random(data.len());
                    data[at] = random(256) as u8;
                }
                if random(4) == 0 {
                    data.truncate(random(data.len()));
                }
                if let Ok(file) = tempfile::NamedTempFile::new() {
                    std::fs::write(file.path(), &data).unwrap();
                    let rules = Rules {
                        pixels: Some(1 << 20),
                        ..RULES
                    };
                    let _ = PictureFile::open(file.path()).and_then(|file| {
                        let count = file.frame_count()?;
                        file.frame(count - 1, &rules)
                    });
                }
            }
        }
    }

    #[test]
    fn each_frame_is_a_picture_of_its_own() {
        let mut data = io::Cursor::new(Vec::new());
        let mut encoder = TiffEncoder::new_big(&mut data).unwrap();
        for gray in [10, 20, 30] {
            encoder
                .write_image::<colortype::Gray8>(1, 1, &[gray])
                .unwrap();
        }
        let data = data.into_inner();
        let lists = Lists::new(&data).unwrap();
        assert_eq!(lists.frames().unwrap().len(), 3);
        let place = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(place.path(), &data).unwrap();
        let file = PictureFile::open(place.path()).unwrap();
        for (index, gray) in [10, 20, 30].into_iter().enumerate() {
            let Pixels::Gray(image) = file.frame(index, &RULES).unwrap().picture.pixels else {
                panic!("it has colors");
            };
            assert_eq!(image.into_raw(), [gray]);
        }
    }
}
