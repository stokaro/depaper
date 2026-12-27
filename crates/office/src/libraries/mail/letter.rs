//! What a mail says: its header, its texts, its pictures and its attachments.

use std::borrow::Cow;

use encoding_rs::{EUC_KR, Encoding, GBK, ISO_2022_JP, REPLACEMENT, UTF_8, WINDOWS_1252};
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{Offset, TimeZone};
use mail_parser::{
    Address, AddressList, DecodeProblems, Header, HeaderName, Message, MessageParser, MessagePart,
    PartFlags, PartKind,
};

use crate::{Damage, Error, Result};

#[derive(Debug)]
pub struct Letter {
    pub subject: String,
    /// Each address in full: `Name <address>`.
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub date: Option<When>,
    pub attachments: Vec<Attachment>,
    /// The HTML parts, also those of a mail inside of this one.
    pub html: Vec<String>,
    /// The parts with plain text, in the same way.
    pub plain: Vec<String>,
    pub pictures: Vec<Picture>,
    /// Parts that nobody looked into, because there are too many of them or
    /// because they are too deep inside each other.
    pub closed_parts: u64,
    /// The names of charsets that Depaper cannot read, or not all of it.
    pub charsets: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Attachment {
    /// Empty if the mail has none.
    pub name: String,
    pub size: usize,
}

/// A part that the HTML can show.
#[derive(Debug)]
pub struct Picture {
    /// Without `cid:`.
    pub id: String,
    /// The address that the picture had, from `Content-Location`.
    pub place: String,
    pub content: Vec<u8>,
}

impl Picture {
    /// Whether the first bytes are from a format with pixels that the library
    /// reads. A drawing in SVG could name other files.
    pub fn is_drawn(&self) -> bool {
        let is_webp = self.content.get(8..12) == Some(b"WEBP");
        let starts: [&[u8]; 6] = [
            b"\x89PNG\r\n\x1a\n",
            b"\xff\xd8\xff",
            b"GIF8",
            b"BM",
            b"II*\0",
            b"MM\0*",
        ];
        is_webp || starts.iter().any(|start| self.content.starts_with(start))
    }
}

/// The time in the header of a mail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    time: DateTime,
    /// Nothing if the header does not say it. The time then counts in the zone
    /// of the server.
    offset: Option<Offset>,
}

impl Letter {
    /// # Errors
    ///
    /// The file is no mail.
    pub fn read(content: &[u8]) -> Result<Self> {
        let content = with_readable_header(content);
        let message = open(&content)?;
        let headers = message.headers();
        let mut letter = Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: addresses(headers.all_from()),
            to: addresses(headers.all_to()),
            cc: addresses(headers.all_cc()),
            bcc: addresses(headers.all_bcc()),
            date: headers
                .get(HeaderName::Date)
                .and_then(|header| date(&raw(&header))),
            attachments: Vec::new(),
            html: Vec::new(),
            plain: Vec::new(),
            pictures: Vec::new(),
            closed_parts: 0,
            charsets: Vec::new(),
        };
        let is_damaged = |text: &String| text.contains(char::REPLACEMENT_CHARACTER);
        let lists = [&letter.from, &letter.to, &letter.cc, &letter.bcc];
        if is_damaged(&letter.subject) || lists.iter().any(|list| list.iter().any(is_damaged)) {
            letter.charsets = headers
                .iter()
                .filter_map(|header| charset(&header))
                .collect();
        }
        for part in message.parts() {
            letter.add(&part);
        }
        Ok(letter)
    }

    fn add(&mut self, part: &MessagePart<'_>) {
        let closed = PartFlags::LIMIT_REACHED | PartFlags::NESTING_LIMIT;
        self.closed_parts += u64::from(part.flags().intersects(closed));
        let kind = part.kind();
        let is_file = part.attachment_name().is_some_and(|name| !name.is_empty())
            || part
                .content_disposition()
                .is_some_and(|value| value.is_attachment());
        match kind {
            PartKind::Multipart => return,
            PartKind::Text if !is_file && is_plain(part) => {
                let (text, charset) = text(part, false);
                self.plain.push(text);
                self.charsets.extend(charset);
                return;
            }
            PartKind::Html if !is_file => {
                let (text, charset) = text(part, true);
                self.html.push(text);
                self.charsets.extend(charset);
                return;
            }
            _ => {}
        }
        let is_mail = matches!(kind, PartKind::Message(_));
        if !is_file && !is_mail && is_technical(part) {
            return;
        }
        self.attachments.push(Attachment {
            name: one_line(part.attachment_name().unwrap_or_default()),
            size: if is_mail {
                part.raw_body().len()
            } else {
                part.decoded_len()
            },
        });
        let id = part.content_id().unwrap_or_default();
        let place = part.content_location().unwrap_or_default();
        if !is_mail && !(id.is_empty() && place.is_empty()) {
            self.pictures.push(Picture {
                id: id.trim().trim_matches(['<', '>']).to_owned(),
                place: place.trim().to_owned(),
                content: part.decoded().into_owned(),
            });
        }
    }
}

/// Every header line with its name in lower case and its value as it is in the
/// mail. Lines with the same name are one entry.
pub fn header(content: &[u8]) -> Result<Vec<(String, String)>> {
    let content = with_readable_header(content);
    let message = open(&content)?;
    let mut lines: Vec<(String, String)> = Vec::new();
    for header in &message.headers() {
        let name = header.raw_name().trim().to_ascii_lowercase();
        let value = raw(&header);
        match lines.iter_mut().find(|(known, _)| *known == name) {
            Some((_, values)) => {
                values.push_str(", ");
                values.push_str(&value);
            }
            None => lines.push((name, value)),
        }
    }
    Ok(lines)
}

pub(super) fn open(content: &[u8]) -> Result<Message<'_>> {
    let message = MessageParser::default().parse(content);
    let message = message.filter(|message| message.headers().has_known());
    message.ok_or(Error::Unreadable(Damage::NoMail))
}

/// The name of a charset in `=?name?B?...?=` whose letters the parser cannot read.
fn charset(header: &Header<'_>) -> Option<String> {
    let value = raw(header);
    let mut names = value
        .split("=?")
        .skip(1)
        .filter_map(|word| word.split('?').next());
    let is_known = |name: &str| {
        let known = Encoding::for_label(name.split('*').next().unwrap_or(name).as_bytes());
        known.is_some_and(|known| known != REPLACEMENT)
    };
    let unknown = names.find(|name| !is_known(name))?;
    Some(unknown.to_ascii_lowercase())
}

pub(super) fn raw(header: &Header<'_>) -> String {
    let value = String::from_utf8_lossy(header.raw_value());
    value.trim().to_owned()
}

/// The mail with a header that the parser reads as a whole. Old programs wrote the
/// letters of Windows into it. Some scripts forget the empty line after it, and the
/// parser would drop the words up to the next one. A line without a name can also be in
/// the middle of it, and the lines after it still count.
pub(super) fn with_readable_header(content: &[u8]) -> Cow<'_, [u8]> {
    let last_known = last_known_line(content);
    let mut header = Vec::new();
    let mut end = 0;
    let mut is_subject = false;
    for line in content.split_inclusive(|sign| *sign == b'\n') {
        if line.trim_ascii().is_empty() && !starts_with_space(line) {
            break;
        }
        if starts_with_space(line) {
            header.extend_from_slice(line);
        } else if header.trim_ascii_end().ends_with(b";") && is_parameter(line) {
            header.extend([b" ", line].concat());
        } else if let Some((name, value)) = name_and_value(line) {
            is_subject = name.eq_ignore_ascii_case(b"subject");
            header.extend([name, value].concat());
        } else if end == 0 {
            // A file with many mails has another line before each of them.
            header.extend_from_slice(line);
        } else if end < last_known {
            let start: &[u8] = if is_subject { b" " } else { LINE_WITHOUT_NAME };
            header.extend([start, line].concat());
        } else {
            header.extend(b"\r\n");
            break;
        }
        end += line.len();
    }
    let header = readable(&header);
    match content.split_at(end) {
        (same, _) if same == header.as_bytes() => content.into(),
        (_, rest) => [header.as_bytes(), rest].concat().into(),
    }
}

/// The details of the file show such a line under this name.
const LINE_WITHOUT_NAME: &[u8] = b"X-Line-Without-Name: ";

fn starts_with_space(line: &[u8]) -> bool {
    line.starts_with(b" ") || line.starts_with(b"\t")
}

/// `boundary="mm"` belongs to the line before it, also without a space at its start.
/// Without it, nobody finds the parts of the mail.
fn is_parameter(line: &[u8]) -> bool {
    let name = line.split(|sign| *sign == b'=').next().unwrap_or_default();
    let is_name = |sign: &u8| sign.is_ascii_alphanumeric() || b"-*".contains(sign);
    name.len() < line.len() && !name.is_empty() && name.iter().all(is_name)
}

/// The value begins with the colon. A space before it is an old form.
fn name_and_value(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = line.iter().position(|sign| *sign == b':')?;
    let (name, value) = line.split_at(end);
    let name = name.trim_ascii_end();
    (!name.is_empty() && name.iter().all(u8::is_ascii_graphic)).then_some((name, value))
}

/// Where the last line begins that can only be from a header. A text has no such line,
/// and a header without one can end at each line without a name.
fn last_known_line(content: &[u8]) -> usize {
    const KNOWN: [&[u8]; 5] = [
        b"content-type",
        b"date",
        b"message-id",
        b"mime-version",
        b"received",
    ];
    let mut place = 0;
    let mut last = 0;
    for line in content.split_inclusive(|sign| *sign == b'\n') {
        if line.trim_ascii().is_empty() {
            break;
        }
        let name = name_and_value(line).map(|(name, _)| name.to_ascii_lowercase());
        if name.is_some_and(|name| KNOWN.contains(&name.as_slice())) {
            last = place;
        }
        place += line.len();
    }
    last
}

/// What is UTF-8 stays it, and each other byte is a letter of Windows. So one broken
/// letter does not change all others.
fn readable(content: &[u8]) -> String {
    let mut text = String::with_capacity(content.len());
    for part in content.utf8_chunks() {
        text.push_str(part.valid());
        text.push_str(&WINDOWS_1252.decode_without_bom_handling(part.invalid()).0);
    }
    text
}

fn addresses<'m>(lists: impl Iterator<Item = AddressList<'m>>) -> Vec<String> {
    let mailboxes = lists.flat_map(|list| {
        let list: Vec<_> = list.iter().collect();
        list.into_iter().flat_map(|entry| match entry {
            Address::Mailbox(mailbox) => vec![mailbox],
            Address::Group(group) => group.mailboxes().collect(),
        })
    });
    let full = mailboxes.map(|mailbox| {
        let name = one_line(mailbox.name().unwrap_or_default());
        let address = one_line(mailbox.address().unwrap_or_default());
        match (name.is_empty(), address.is_empty()) {
            (true, _) => address,
            (_, true) => name,
            _ => format!("{name} <{address}>"),
        }
    });
    full.filter(|address| !address.is_empty()).collect()
}

/// Other kinds of text are files: a calendar, a table, the header of a mail that
/// was not delivered.
fn is_plain(part: &MessagePart<'_>) -> bool {
    let kind = part.content_type();
    kind.is_none_or(|kind| {
        kind.subtype()
            .is_none_or(|kind| kind.eq_ignore_ascii_case("plain"))
    })
}

/// Parts for programs, which no person has attached: a signature, what a server says
/// about a mail that did not arrive, and other forms of the same message.
pub(super) fn is_technical(part: &MessagePart<'_>) -> bool {
    const TYPES: [&str; 10] = [
        "application/pgp-encrypted",
        "application/pgp-signature",
        "application/pkcs7-signature",
        "application/x-pkcs7-signature",
        "message/delivery-status",
        "message/disposition-notification",
        "text/calendar",
        "text/rfc822-headers",
        "text/watch-html",
        "text/x-amp-html",
    ];
    let kind = part.content_type().and_then(|kind| {
        let name = format!("{}/{}", kind.ctype(), kind.subtype()?);
        Some(name.to_ascii_lowercase())
    });
    kind.is_some_and(|kind| TYPES.contains(&kind.as_str()))
}

/// The text of a part, and the name of its charset if some letters cannot be right.
fn text(part: &MessagePart<'_>, is_html: bool) -> (String, Option<String>) {
    let content = part.decoded();
    let kind = part.content_type();
    let label = kind
        .as_ref()
        .and_then(|kind| kind.attribute("charset"))
        .map(str::to_owned);
    let label = label.or_else(|| {
        is_html
            .then(|| craft_html::declared_charset(&content))
            .flatten()
    });
    let label = label.unwrap_or_default().trim().to_ascii_lowercase();
    let is_known = Encoding::for_label(label.as_bytes()).is_some_and(|known| known != REPLACEMENT);
    // This parser also knows UTF-7 and a charset of DOS.
    if !(is_known || label.is_empty())
        && let Some((text, problems)) = part.text_checked()
        && !problems.intersects(DecodeProblems::UNKNOWN_CHARSET)
        && !text.contains(char::REPLACEMENT_CHARACTER)
    {
        return (text.into_owned(), None);
    }
    let (text, is_right) = decode(&content, &label);
    (text, (!is_right).then_some(label))
}

/// Many programs name no charset or a wrong one. A text that is UTF-8 is hardly
/// ever something else, and all bytes are letters in the one of Windows. Also says
/// whether the letters are the ones of the sender, as far as somebody can know it.
fn decode(content: &[u8], label: &str) -> (String, bool) {
    // A Korean, a Chinese and another Chinese charset with seven bits for each sign.
    let seven_bits = match label {
        "iso-2022-kr" | "csiso2022kr" => {
            let content = without(content, b"\x1b$)C");
            Some((EUC_KR, with_high_bits(&content, b"\x0e", b"\x0f")))
        }
        "iso-2022-cn" | "iso-2022-cn-ext" => {
            let content = without(content, b"\x1b$)A");
            Some((GBK, with_high_bits(&content, b"\x0e", b"\x0f")))
        }
        "hz-gb-2312" | "hz" => {
            let content = without(&without(content, b"~\r\n"), b"~\n");
            Some((GBK, with_high_bits(&content, b"~{", b"~}")))
        }
        _ => None,
    };
    if let Some((encoding, content)) = seven_bits {
        let (text, _, has_errors) = encoding.decode(&content);
        let text = match label.starts_with("hz") {
            true => text.replace("~~", "~"),
            false => text.into_owned(),
        };
        // This sign begins the letters of another list, which is not here.
        let is_right = !has_errors && !text.contains('\x1b');
        return (text, is_right);
    }
    let named = Encoding::for_label(label.as_bytes()).filter(|named| *named != REPLACEMENT);
    let is_japanese = label.starts_with("iso-2022-jp");
    let named = named.or(is_japanese.then_some(ISO_2022_JP));
    let is_ascii = ASCII.contains(&label);
    match named.filter(|named| *named != UTF_8 && !is_ascii) {
        Some(encoding) => {
            let (text, _, has_errors) = encoding.decode(content);
            (text.into_owned(), !has_errors)
        }
        None => {
            let is_utf_8 = std::str::from_utf8(content).is_ok();
            let is_right = is_utf_8 || is_ascii || named.is_some() || label.is_empty();
            // A mark at the start says more than the name.
            let marked = Encoding::for_bom(content);
            match marked {
                Some((marked, _)) if marked != UTF_8 => {
                    let (text, _, has_errors) = marked.decode(content);
                    (text.into_owned(), !has_errors)
                }
                marked => {
                    let start = marked.map_or(0, |(_, length)| length);
                    let content = content.get(start..).unwrap_or_default();
                    (readable(content), is_right)
                }
            }
        }
    }
}

/// The names of ASCII. A program that writes one of them often sends other letters too.
const ASCII: [&str; 8] = [
    "ansi_x3.4-1968",
    "ansi_x3.4-1986",
    "ascii",
    "cp367",
    "csascii",
    "ibm367",
    "iso646-us",
    "us-ascii",
];

fn without(content: &[u8], sign: &[u8]) -> Vec<u8> {
    let mut kept = Vec::with_capacity(content.len());
    let mut rest = content;
    while let Some((first, after)) = rest.split_first() {
        rest = rest.strip_prefix(sign).unwrap_or_else(|| {
            kept.push(*first);
            after
        });
    }
    kept
}

/// Two old charsets for mails write a letter as two signs of ASCII, between a sign for
/// the begin and one for the end. With the highest bit, it is the usual charset of
/// the language.
fn with_high_bits(content: &[u8], begin: &[u8], end: &[u8]) -> Vec<u8> {
    let mut is_inside = false;
    let mut bytes = Vec::with_capacity(content.len());
    let mut rest = content;
    while let Some((first, after)) = rest.split_first() {
        let change = [(begin, true), (end, false)]
            .into_iter()
            .find_map(|(sign, inside)| Some((rest.strip_prefix(sign)?, inside)));
        if let Some((after, inside)) = change {
            (rest, is_inside) = (after, inside);
            continue;
        }
        let is_letter = is_inside && first.is_ascii_graphic();
        bytes.push(if is_letter { first | 0x80 } else { *first });
        rest = after;
    }
    bytes
}

/// `Tue, 3 Feb 2026 11:00:00 +0100`. The day of the week, the seconds and the zone
/// can be missing.
pub(super) fn date(text: &str) -> Option<When> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let text = without_comments(text)
        .to_ascii_lowercase()
        .replace(',', " ");
    let mut words = text.split_ascii_whitespace().peekable();
    words.next_if(|word| word.starts_with(|sign: char| sign.is_ascii_alphabetic()));
    let day = words.next()?.parse().ok()?;
    let month = words.next()?;
    let month = MONTHS
        .iter()
        .zip(1..)
        .find(|(name, _)| month.starts_with(**name))?
        .1;
    let year: i16 = match words.next()?.parse().ok()? {
        year @ 0..50 => 2000 + year,
        year @ 50..1000 => 1900 + year,
        year => year,
    };
    let mut time = words.next()?.split(':').map(|part| part.parse::<i8>().ok());
    let (hour, minute) = (time.next()??, time.next()??);
    // A minute can have a second more, and no calendar here knows it.
    let second = time.next().unwrap_or(Some(0))?.min(59);
    let time = Time::new(hour, minute, second, 0).ok()?;
    Some(When {
        time: Date::new(year, month, day).ok()?.to_datetime(time),
        offset: words.next().and_then(offset),
    })
}

/// Nothing for `-0000`, which says that the sender does not know the zone, and
/// for a name that has more than one meaning.
fn offset(zone: &str) -> Option<Offset> {
    let hours = match zone {
        "-0000" => return None,
        "gmt" | "ut" | "utc" | "z" => 0,
        "edt" => -4,
        "est" | "cdt" => -5,
        "cst" | "mdt" => -6,
        "mst" | "pdt" => -7,
        "pst" => -8,
        _ => {
            let (sign, digits) = match zone.split_at_checked(1)? {
                ("+", digits) => (1, digits),
                ("-", digits) => (-1, digits),
                _ => return None,
            };
            let digits = digits.replace(':', "");
            let number: i32 = digits.parse().ok().filter(|_| digits.len() == 4)?;
            let minutes = number / 100 * 60 + number % 100;
            return Offset::from_seconds(sign * minutes * 60).ok();
        }
    };
    Offset::from_hours(hours).ok()
}

fn without_comments(text: &str) -> String {
    let mut depth = 0_u32;
    let is_outside = |sign: &char| {
        depth += u32::from(*sign == '(');
        let is_outside = depth == 0;
        depth = depth.saturating_sub(u32::from(*sign == ')'));
        is_outside
    };
    text.chars().filter(is_outside).collect()
}

impl When {
    /// In the time zone of the server.
    pub fn at(&self, zone: &TimeZone) -> DateTime {
        let time = self
            .offset
            .and_then(|offset| offset.to_timestamp(self.time).ok());
        time.map_or(self.time, |time| zone.to_datetime(time))
    }

    /// The point in time. `zone` is the one of the server.
    pub fn microseconds(&self, zone: &TimeZone) -> Option<i64> {
        let time = match self.offset {
            Some(offset) => offset.to_timestamp(self.time),
            None => zone.to_ambiguous_timestamp(self.time).compatible(),
        };
        time.ok().map(|time| time.as_microsecond())
    }

    /// As a point in time, or without a zone.
    pub fn text(&self) -> String {
        match self.offset.map(|offset| offset.to_timestamp(self.time)) {
            Some(Ok(time)) => time.to_string(),
            _ => self.time.to_string(),
        }
    }

    /// `2026-02-03 10:00:00 UTC`, for the details of a file.
    pub fn with_zone(&self, zone: &TimeZone) -> String {
        let time = self.time.strftime("%Y-%m-%d %H:%M:%S");
        let zone = match self.offset {
            Some(offset) if offset == Offset::UTC => "UTC".into(),
            Some(offset) => {
                let sign = if offset.is_negative() { '-' } else { '+' };
                let minutes = offset.seconds().abs() / 60;
                format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
            }
            None => {
                let time = zone.to_ambiguous_timestamp(self.time).compatible();
                let info = |time| zone.to_offset_info(time).abbreviation().to_owned();
                time.map(info).unwrap_or_default()
            }
        };
        format!("{time} {zone}").trim().into()
    }
}

/// Long lines of a header go on in the next line, and nothing else in it needs a
/// sign without a letter.
pub(super) fn one_line(text: &str) -> String {
    let text = text.replace(['\r', '\n', '\t'], " ");
    let text: String = text.chars().filter(|sign| !sign.is_control()).collect();
    text.trim().into()
}

impl Attachment {
    /// `1.55 KiB`.
    pub fn size(&self) -> String {
        match self.size {
            1 => "1 Byte".into(),
            0..1024 => format!("{} Bytes", self.size),
            _ => {
                let mut size = self.size as f64 / 1024.0;
                let mut units = ["KiB", "MiB", "GiB"].into_iter();
                let mut unit = units.next().unwrap_or_default();
                for larger in units {
                    if size < 1024.0 {
                        break;
                    }
                    (size, unit) = (size / 1024.0, larger);
                }
                format!("{size:.2} {unit}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(header: &[u8], body: &[u8]) -> Letter {
        Letter::read(&[header, b"\r\n\r\n", body].concat()).unwrap()
    }

    fn html_of(kind: &str, body: &[u8]) -> String {
        let header = format!("From: a@b.test\r\nContent-Type: text/html{kind}");
        letter(header.as_bytes(), body).html.remove(0)
    }

    #[test]
    fn old_letters_in_a_header_are_read() {
        for (subject, wanted) in [
            (
                &b"=?iso-8859-1?Q?Gr=FC=DFe_aus?= =?utf-8?B?S8O2bG4=?="[..],
                "Grüße ausKöln",
            ),
            // One letter is in two parts.
            (b"=?utf-8?B?w6TD?= =?utf-8?B?tg==?=", "äö"),
            (b"=?gb2312?B?1tC5+g==?=", "中国"),
            (b"=?iso-2022-jp?B?GyRCRnxLXBsoQg==?=", "日本"),
            ("Grüße roh".as_bytes(), "Grüße roh"),
            (b"Gr\xfc\xdfe alt", "Grüße alt"),
            (b"One\r\n two\r\n\tthree", "One two three"),
            (b"", ""),
        ] {
            let subject = [b"From: a@b.test\r\nSubject: ", subject].concat();
            assert_eq!(letter(&subject, b"").subject, wanted);
        }
        assert_eq!(letter(b"From: a@b.test", b"").subject, "");
    }

    #[test]
    fn a_charset_that_nobody_can_read_is_named() {
        for (header, body, wanted) in [
            (
                "Content-Type: text/plain; charset=IBM437",
                &b"Gr\x94\xe1e"[..],
                &["ibm437"][..],
            ),
            (
                "Content-Type: text/plain; charset=x-own",
                b"K\xf6ln",
                &["x-own"],
            ),
            (
                "Content-Type: text/plain; charset=x-own",
                "Köln".as_bytes(),
                &[],
            ),
            ("Content-Type: text/plain; charset=utf-8", b"K\xf6ln", &[]),
            (
                "Content-Type: text/plain; charset=iso-2022-cn-ext",
                b"\x1b$)E\x0eVPND\x0f",
                &["iso-2022-cn-ext"],
            ),
            (
                "Content-Type: text/plain; charset=big5",
                b"\xff\xff",
                &["big5"],
            ),
            (
                "Subject: =?utf-8?q?a?= =?ISO-2022-KR?B?DkdRDw==?=",
                b"x",
                &["iso-2022-kr"],
            ),
            ("Subject: =?iso-8859-1*de?q?K=F6ln?=", b"x", &[]),
        ] {
            let header = format!("From: a@b.test\r\n{header}");
            assert_eq!(letter(header.as_bytes(), body).charsets, wanted, "{header}");
        }
    }

    #[test]
    fn a_header_ends_where_its_lines_end() {
        let plain = |mail: &str| {
            let letter = Letter::read(mail.as_bytes()).unwrap();
            (letter.subject, letter.plain.concat().trim().to_owned())
        };
        let start = "From: a@b.test\nSubject: Backup report";
        for (rest, body) in [
            ("\n\nWords: 5\n", "Words: 5"),
            (
                "\nThe backup has ended.\n\nBye",
                "The backup has ended.\n\nBye",
            ),
            ("\r\n \r\nThe backup: it ended\r\n", "The backup: it ended"),
            (
                "\nof the week\nTo: c@d.test\n\nBye",
                "of the week\nTo: c@d.test\n\nBye",
            ),
            ("\nGr\u{fc}\u{df}e: x\n\nBye", "Gr\u{fc}\u{df}e: x\n\nBye"),
            ("\nX-Known: x\n\nBye", "Bye"),
        ] {
            let read = plain(&format!("{start}{rest}"));
            assert_eq!(read, ("Backup report".into(), body.into()), "{rest}");
        }
        let long =
            plain("From a@b.test Tue Feb  3 11:05:00 2026\nFrom: a@b.test\nSubject: a\n b\n\nx");
        assert_eq!(long, ("a b".into(), "x".into()));
    }

    /// Programs and servers put odd lines into a header, and what follows still counts.
    #[test]
    fn an_odd_line_does_not_end_the_header() {
        let rest = "Date: Tue, 03 Feb 2026 11:05:00 +0100\nMIME-Version: 1.0\n\
            Content-Type: text/html\n\n<p>Words</p>";
        for (lines, subject, kept) in [
            ("Subject : Order\n", "Order", None),
            ("Subject: Order\nof today\n", "Order of today", None),
            ("Subject: Order\n???\n", "Order ???", None),
            (
                "Subject: Order\nTo: b@c.test\n>From x@y.test Tue\n",
                "Order",
                Some(">From x@y.test Tue"),
            ),
            (
                "X-A: 1\nX-Spam Report: ok\nSubject: Order\n",
                "Order",
                Some("X-Spam Report: ok"),
            ),
            (
                "X-A: 1\nGr\u{f6}\u{df}e: 5\nSubject: Order\n",
                "Order",
                Some("Gr\u{f6}\u{df}e: 5"),
            ),
        ] {
            let mail = format!("From: a@b.test\n{lines}{rest}");
            let letter = Letter::read(mail.as_bytes()).unwrap();
            assert_eq!(letter.subject, subject, "{lines}");
            assert_eq!(letter.from, ["a@b.test"], "{lines}");
            assert_eq!(letter.html.concat().trim(), "<p>Words</p>", "{lines}");
            assert!(letter.date.is_some() && letter.plain.is_empty(), "{lines}");
            let header = header(mail.as_bytes()).unwrap();
            let odd = header
                .iter()
                .find(|(name, _)| name == "x-line-without-name");
            assert_eq!(odd.map(|(_, line)| line.as_str()), kept, "{lines}");
        }
        let mail = "From: a@b.test\nContent-Type: multipart/mixed;\nboundary=\"m:m\"\n\n\
            --m:m\nContent-Type: text/plain\n\nWords\n--m:m--\n";
        let letter = Letter::read(mail.as_bytes()).unwrap();
        assert_eq!(
            (letter.plain.concat().trim(), letter.attachments.len()),
            ("Words", 0)
        );
        // The letters of Windows and of UTF-8 can be in one header.
        let mail = b"From: a@b.test\nSubject: Gr\xc3\xb6\xc3\x9fe f\xfcr\n\nx";
        assert_eq!(Letter::read(mail).unwrap().subject, "Größe für");
    }

    /// Each line is looked at once.
    #[test]
    fn a_header_of_odd_lines_needs_no_long_time() {
        let mail = format!("From: a@b.test\n{}Date: x\n\nx", "odd\n".repeat(500_000));
        let start = std::time::Instant::now();
        assert_eq!(Letter::read(mail.as_bytes()).unwrap().plain, ["x"]);
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
    }

    #[test]
    fn each_address_has_its_name() {
        let header = b"From: Ada <ada@b.test>, second@b.test\r\n\
            To: \"Beispiel, Erika\" <erika@b.test>, bob@b.test (Bob)\r\nTo: more@b.test\r\n\
            Cc: Team: one@b.test, Two <two@b.test>;, undisclosed-recipients:;";
        let letter = letter(header, b"");
        assert_eq!(letter.from, ["Ada <ada@b.test>", "second@b.test"]);
        assert_eq!(
            letter.to,
            [
                "Beispiel, Erika <erika@b.test>",
                "Bob <bob@b.test>",
                "more@b.test"
            ]
        );
        assert_eq!(letter.cc, ["one@b.test", "Two <two@b.test>"]);
        assert_eq!(letter.bcc, [""; 0]);
    }

    #[test]
    fn a_text_with_a_wrong_or_no_charset_keeps_its_letters() {
        for (kind, body, wanted) in [
            ("; charset=utf-8", "Köln".as_bytes(), "Köln"),
            ("; charset=us-ascii", "Köln".as_bytes(), "Köln"),
            ("; charset=x-unknown", "Köln".as_bytes(), "Köln"),
            ("; charset=utf-8", b"K\xf6ln", "Köln"),
            ("", b"K\xf6ln", "Köln"),
            ("; charset=iso-8859-1", b"5 \x80 \x96 gut", "5 € – gut"),
            ("; charset=koi8-r", b"\xe4\xc1", "Да"),
            ("; charset=utf-7", b"K+APY-ln", "Köln"),
            ("; charset=ibm850", b"Gr\x94\xe1e", "Größe"),
            (
                "; charset=ISO-2022-KR",
                b"\x1b$)C\x0eGQ19>n\x0f a~~b",
                "한국어 a~~b",
            ),
            ("; charset=hz-gb-2312", b"~{VP~\r\nND~} a~~b", "中文 a~b"),
            ("; charset=iso-2022-jp-2", b"\x1b$B$\"\x1b(B a", "あ a"),
            (
                "; charset=iso-2022-cn",
                b"\x1b$)A\x0eVPND\x0f a~~b",
                "中文 a~~b",
            ),
            ("; charset=ANSI_X3.4-1968", "Größe".as_bytes(), "Größe"),
            ("; charset=ANSI_X3.4-1968", b"Gr\xf6\xdfe", "Größe"),
            // One broken letter is no reason to read the others in another way.
            (
                "; charset=utf-8",
                b"Gr\xc3\xb6\xc3\x9fe, f\xfcr Kl\xc3",
                "Größe, für KlÃ",
            ),
            ("", "\u{feff}Größe".as_bytes(), "Größe"),
            ("; charset=utf-8", b"\xff\xfeG\0r\0\xf6\0", "Grö"),
            (
                "",
                b"<meta charset=koi8-r>\xe4\xc1",
                "<meta charset=koi8-r>Да",
            ),
        ] {
            assert_eq!(html_of(kind, body), wanted, "{kind}");
        }
    }

    #[test]
    fn every_part_that_is_no_text_of_the_message_is_an_attachment() {
        let part = |header: &str, body: &str| format!("--x\r\n{header}\r\n\r\n{body}\r\n");
        let inner = "From: c@d.test\r\nSubject: Inner\r\nContent-Type: multipart/mixed; \
            boundary=y\r\n\r\n--y\r\nContent-Type: text/plain\r\n\r\nInner words\r\n--y\r\n\
            Content-Type: application/pdf; name=inner.pdf\r\n\r\n123\r\n--y--";
        let parts = [
            part("Content-Type: text/plain", "First"),
            part(
                "Content-Type: text/plain\r\nContent-Disposition: inline",
                "Second",
            ),
            part("Content-Type: text/plain; name=notes.txt", "In a file"),
            part(
                "Content-Type: text/html\r\nContent-Disposition: attachment",
                "Also",
            ),
            part("Content-Type: text/calendar", "BEGIN:VCALENDAR"),
            part(
                "Content-Type: image/png\r\nContent-ID: <one@b.test>",
                "Picture",
            ),
            part(
                "Content-Type: application/pdf\r\nContent-Disposition: attachment; \
                 filename*0*=utf-8''a%20very%20; filename*1*=l%C3%B6ng.pdf",
                "",
            ),
            part("Content-Type: message/rfc822", inner),
            part("Content-Type: application/pgp-signature", "For a program"),
            part("Content-Type: text/x-amp-html", "The same message"),
            part(
                "Content-Type: image/png\r\nContent-Location: http://b.test/a.png",
                "Other",
            ),
        ];
        let body = parts.concat() + "--x--\r\n";
        let header = b"From: a@b.test\r\nContent-Type: multipart/mixed; boundary=x";
        let letter = letter(header, body.as_bytes());
        assert_eq!(letter.plain, ["First", "Second", "Inner words"]);
        assert_eq!(letter.html, [""; 0]);
        let files = letter.attachments.iter();
        let files: Vec<_> = files.map(|file| (file.name.as_str(), file.size)).collect();
        assert_eq!(
            files,
            [
                ("notes.txt", 9),
                ("", 4),
                ("", 7),
                ("a very löng.pdf", 0),
                ("", inner.len()),
                ("inner.pdf", 3),
                ("", 5),
            ]
        );
        let pictures = letter.pictures.iter();
        let names: Vec<_> = pictures
            .map(|picture| (picture.id.as_str(), picture.place.as_str()))
            .collect();
        assert_eq!(names, [("one@b.test", ""), ("", "http://b.test/a.png")]);
        assert_eq!(letter.closed_parts, 0);
    }

    #[test]
    fn a_date_can_have_many_forms() {
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        for (text, at, with_zone) in [
            (
                "Fri, 01 Mar 2024 23:30:00 -0500",
                "2024-03-02T05:30:00",
                "UTC-05:00",
            ),
            (
                "Fri, 01 Mar 2024 23:30:00 EST",
                "2024-03-02T05:30:00",
                "UTC-05:00",
            ),
            ("1 Mar 2024 23:30 GMT", "2024-03-02T00:30:00", "UTC"),
            (
                "Fri, 1 Mar 24 23:30:00 +0100 (CET)",
                "2024-03-01T23:30:00",
                "UTC+01:00",
            ),
            (
                "Fri, 1 Mar 99 23:30:60 +0530",
                "1999-03-01T19:00:59",
                "UTC+05:30",
            ),
            // These do not know their zone, so it is the one of the server.
            ("Fri, 01 Mar 2024 23:30:00", "2024-03-01T23:30:00", "+01"),
            (
                "Fri, 01 Mar 2024 23:30:00 -0000",
                "2024-03-01T23:30:00",
                "+01",
            ),
            (
                "Fri, 01 Mar 2024 23:30:00 Local",
                "2024-03-01T23:30:00",
                "+01",
            ),
        ] {
            let when = date(text).expect(text);
            assert_eq!(when.at(&zone).to_string(), at, "{text}");
            assert!(
                when.with_zone(&zone).ends_with(&format!(" {with_zone}")),
                "{text}"
            );
        }
        for text in [
            "",
            "some day in March",
            "2024-03-01 23:30:00",
            "32 Mar 2024 10:00 +0000",
        ] {
            assert_eq!(date(text), None, "{text}");
        }
    }

    #[test]
    fn a_size_has_the_unit_that_a_person_reads() {
        for (size, wanted) in [
            (0, "0 Bytes"),
            (1, "1 Byte"),
            (1023, "1023 Bytes"),
            (1024, "1.00 KiB"),
            (1590, "1.55 KiB"),
            (1 << 20, "1.00 MiB"),
            (3 << 30, "3.00 GiB"),
        ] {
            assert_eq!(
                Attachment {
                    name: String::new(),
                    size
                }
                .size(),
                wanted
            );
        }
    }
}
