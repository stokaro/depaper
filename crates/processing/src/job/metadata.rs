//! What a reader finds in the properties of a file.

use std::collections::BTreeSet;

use crate::pdf::{Dictionary, Object, PdfFile, decode_text, encode_text};
use crate::settings::{Output, Settings};

/// Real ones have some kilobytes.
const LARGEST_XMP: usize = 4 << 20;
const PRODUCER: &str = concat!("Depaper ", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    /// The program that made the original.
    pub creator: Option<String>,
    pub created: Option<Moment>,
    /// The main language, which a screen reader needs.
    pub language: Option<String>,
}

/// A date of a PDF: `D:20250417083015+02'00'`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Year, month, day, hour, minute, second.
    parts: [u16; 6],
    /// Minutes to the east of Greenwich.
    zone: i16,
}

impl Metadata {
    /// The entries of the source, and what could not be read.
    pub fn of(source: &PdfFile) -> (Self, Vec<String>) {
        let nothing = Dictionary::new();
        let info = source
            .dictionary(source.trailer(), "Info")
            .unwrap_or(&nothing);
        let text = |entries: &Dictionary, key: &str| {
            let text = source.entry(entries, key).and_then(Object::as_text)?;
            clean(&decode_text(text))
        };
        let created = source.entry(info, "CreationDate").and_then(Object::as_text);
        let moment = created.and_then(Moment::read);
        let catalog = source.catalog().unwrap_or(&nothing);
        let language = text(catalog, "Lang");
        let is_code = |code: &String| {
            let parts = code.split('-');
            let is_part = |part: &str| {
                (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
            };
            parts.clone().all(is_part) && code.len() <= 64
        };
        let metadata = Self {
            title: text(info, "Title"),
            author: text(info, "Author"),
            subject: text(info, "Subject"),
            keywords: text(info, "Keywords"),
            creator: text(info, "Creator"),
            created: moment,
            language: language.filter(is_code),
        };
        let mut lost = Vec::new();
        if created.is_some() && moment.is_none() {
            lost.push("the creation date, which is not valid".into());
        }
        let known = [
            "Title",
            "Author",
            "Subject",
            "Keywords",
            "Creator",
            "CreationDate",
            "Producer",
            "ModDate",
            "Trapped",
        ];
        let is_known = |key: &[u8]| known.iter().any(|known| known.as_bytes() == key);
        let others = info.iter().filter(|(key, _)| !is_known(key)).count();
        if others > 0 {
            lost.push(format!("{others} x own property of the document"));
        }
        let xml = catalog.get("Metadata").and_then(|xml| source.stream(xml));
        if let Some(xml) = xml {
            match xml.decoded(LARGEST_XMP).map(String::from_utf8) {
                Ok(Ok(xml)) => lost.extend(metadata.missing_in(&xml)),
                _ => lost.push("the metadata as XML (XMP), which cannot be read".into()),
            }
        }
        (metadata, lost)
    }

    /// What only the XML of the source has.
    fn missing_in(&self, xml: &str) -> Vec<String> {
        let names = xmp_names(xml);
        let created = self.created.map(Moment::for_pdf);
        let mut missing = Vec::new();
        for (name, value, what) in [
            ("dc:title", &self.title, "the title"),
            ("dc:creator", &self.author, "the author"),
            ("dc:description", &self.subject, "the subject"),
            ("pdf:Keywords", &self.keywords, "the keywords"),
            ("xmp:CreatorTool", &self.creator, "the program that made it"),
            ("xmp:CreateDate", &created, "the creation date"),
        ] {
            if names.contains(name) && value.is_none() {
                missing.push(format!("{what}, which stands only in the XMP metadata"));
            }
        }
        // The structure of the XML, the history of the file, and what the
        // archive file says about itself.
        const OTHERS: [&str; 12] = [
            "dc:creator",
            "dc:description",
            "dc:format",
            "dc:title",
            "pdf:Keywords",
            "pdf:PDFVersion",
            "pdf:Producer",
            "pdf:Trapped",
            "xmp:CreateDate",
            "xmp:CreatorTool",
            "xmp:MetadataDate",
            "xmp:ModifyDate",
        ];
        const GROUPS: [&str; 7] = ["rdf", "x", "xml", "xmlns", "xmpMM", "stEvt", "pdfaid"];
        let own = names.iter().filter(|name| {
            let group = name.split(':').next().unwrap_or_default();
            !OTHERS.contains(name) && !GROUPS.contains(&group)
        });
        match own.count() {
            0 => {}
            count => missing.push(format!("{count} x own property in the XMP metadata")),
        }
        missing
    }

    /// The settings win over the source.
    pub fn with_settings(mut self, settings: &Settings) -> Self {
        let set = |value: &Option<String>| value.as_deref().and_then(clean);
        self.title = set(&settings.title).or(self.title);
        self.author = set(&settings.author).or(self.author);
        self
    }

    pub fn info(&self) -> Dictionary {
        let mut info = Dictionary::new();
        for (key, value) in [
            ("Title", &self.title),
            ("Author", &self.author),
            ("Subject", &self.subject),
            ("Keywords", &self.keywords),
            ("Creator", &self.creator),
        ] {
            if let Some(value) = value {
                info.set(key, Object::Text(encode_text(value)));
            }
        }
        if let Some(created) = self.created {
            info.set("CreationDate", Object::Text(created.for_pdf().into_bytes()));
        }
        info.set("Producer", Object::Text(PRODUCER.into()));
        info
    }

    /// The same entries as XML, with the mark of PDF/A.
    pub fn xmp(&self, output: Output) -> Vec<u8> {
        let escape = |text: &str| {
            let text = text.replace('&', "&amp;").replace('<', "&lt;");
            text.replace('>', "&gt;")
        };
        let mut entries = String::new();
        let mut entry = |value: &Option<String>, before: &str, after: &str| {
            if let Some(value) = value {
                entries += &format!("{before}{}{after}\n", escape(value));
            }
        };
        entry(
            &self.title,
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">",
            "</rdf:li></rdf:Alt></dc:title>",
        );
        entry(
            &self.author,
            "<dc:creator><rdf:Seq><rdf:li>",
            "</rdf:li></rdf:Seq></dc:creator>",
        );
        entry(
            &self.subject,
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">",
            "</rdf:li></rdf:Alt></dc:description>",
        );
        entry(&self.keywords, "<pdf:Keywords>", "</pdf:Keywords>");
        entry(&self.creator, "<xmp:CreatorTool>", "</xmp:CreatorTool>");
        let created = self.created.map(Moment::for_xml);
        entry(&created, "<xmp:CreateDate>", "</xmp:CreateDate>");
        let part = match output {
            Output::Pdf => None,
            Output::PdfA1 => Some(1),
            Output::PdfA2 => Some(2),
            Output::PdfA3 => Some(3),
        };
        let mark = part.map(|part| {
            format!(
                "<pdfaid:part>{part}</pdfaid:part>\n\
                 <pdfaid:conformance>B</pdfaid:conformance>\n"
            )
        });
        let mark = mark.unwrap_or_default();
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
             <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
             <rdf:Description rdf:about=\"\"\n\
             \x20 xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n\
             \x20 xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\"\n\
             \x20 xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n\
             \x20 xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\">\n\
             {mark}<pdf:Producer>{PRODUCER}</pdf:Producer>\n\
             {entries}</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
        )
        .into_bytes()
    }
}

/// The names of all elements and attributes with a namespace.
fn xmp_names(xml: &str) -> BTreeSet<&str> {
    let is_name = |name: &&str| {
        let is_sign = |sign: char| sign.is_alphanumeric() || matches!(sign, ':' | '_' | '-' | '.');
        name.contains(':') && name.chars().all(is_sign)
    };
    let tags = xml
        .split('<')
        .skip(1)
        .filter_map(|part| part.split('>').next());
    let tags = tags.filter(|tag| !tag.starts_with(['/', '?', '!']));
    let names = tags.flat_map(|tag| {
        let element = tag.split([' ', '\t', '\r', '\n', '/']).next();
        // Before each `=` stands the name of an attribute.
        let attributes = tag
            .match_indices('=')
            .filter_map(|(at, _)| tag[..at].trim_end().rsplit(char::is_whitespace).next());
        element.into_iter().chain(attributes)
    });
    names.filter(is_name).collect()
}

/// XML 1.0 has no place for some signs, and PDF/A limits the length.
fn clean(text: &str) -> Option<String> {
    const LONGEST: usize = 8000;
    let is_allowed =
        |letter: &char| !letter.is_control() && !matches!(letter, '\u{fffe}' | '\u{ffff}');
    // A line break stands between two words.
    let words = text.split(['\r', '\n', '\t']).map(str::trim);
    let words = words.filter(|part| !part.is_empty()).collect::<Vec<_>>();
    let text = words.join(" ");
    let text: String = text.chars().filter(is_allowed).take(LONGEST).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl Moment {
    fn read(text: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(text).ok()?.trim_end_matches('\0');
        let text = text.strip_prefix("D:").unwrap_or(text);
        let count = text.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, zone) = text.split_at(count);
        // What is missing has its lowest value.
        const MISSING: &str = "00000101000000";
        if !(4..=14).contains(&count) || count % 2 != 0 {
            return None;
        }
        let digits = format!("{digits}{}", &MISSING[count..]);
        let mut parts = [0; 6];
        for (part, range) in parts
            .iter_mut()
            .zip([0..4, 4..6, 6..8, 8..10, 10..12, 12..14])
        {
            *part = digits[range].parse().ok()?;
        }
        let [year, month, day, hour, minute, second] = parts;
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            4 | 6 | 9 | 11 => 30,
            2 if is_leap => 29,
            2 => 28,
            _ => 31,
        };
        let is_real = year > 0
            && (1..=12).contains(&month)
            && (1..=days).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        is_real.then_some(Self {
            parts,
            zone: read_zone(zone)?,
        })
    }

    fn for_pdf(self) -> String {
        let [year, month, day, hour, minute, second] = self.parts;
        let (sign, hours, minutes) = self.offset();
        format!(
            "D:{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}\
             {sign}{hours:02}'{minutes:02}'"
        )
    }

    fn for_xml(self) -> String {
        let [year, month, day, hour, minute, second] = self.parts;
        let (sign, hours, minutes) = self.offset();
        format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}\
             {sign}{hours:02}:{minutes:02}"
        )
    }

    fn offset(self) -> (char, u16, u16) {
        let sign = if self.zone < 0 { '-' } else { '+' };
        let minutes = self.zone.unsigned_abs();
        (sign, minutes / 60, minutes % 60)
    }
}

/// `Z`, nothing, or a sign with hours and minutes.
fn read_zone(zone: &str) -> Option<i16> {
    let (sign, digits) = match zone.as_bytes().first() {
        None | Some(b'Z') => return Some(0),
        Some(b'+') => (1, &zone[1..]),
        Some(b'-') => (-1, &zone[1..]),
        Some(_) => return None,
    };
    let digits = digits.replace(['\'', ':'], "");
    let (hours, minutes) = match digits.len() {
        2 => (digits.as_str(), "0"),
        4 => digits.split_at_checked(2)?,
        _ => return None,
    };
    let (hours, minutes) = (hours.parse::<i16>().ok()?, minutes.parse::<i16>().ok()?);
    let is_real = (0..=14).contains(&hours) && (0..60).contains(&minutes);
    is_real.then_some(sign * (hours * 60 + minutes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_only_the_xml_has_is_named() {
        let xml = r#"<?xpacket begin=""?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF>
            <rdf:Description rdf:about="" xmlns:dc="a" xmp:CreatorTool = "A tool"
                photoshop:City="Bonn"><dc:title><rdf:Alt><rdf:li xml:lang="de">A</rdf:li>
            </rdf:Alt></dc:title><dc:creator>B</dc:creator><xmpMM:DocumentID>1</xmpMM:DocumentID>
            <pdfaid:part>2</pdfaid:part><acme:Number/></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let metadata = Metadata {
            author: Some("B".into()),
            ..Metadata::default()
        };
        assert_eq!(
            metadata.missing_in(xml),
            [
                "the title, which stands only in the XMP metadata",
                "the program that made it, which stands only in the XMP metadata",
                "2 x own property in the XMP metadata",
            ]
        );
        assert!(metadata.missing_in("no XML = a:b").is_empty());
    }

    #[test]
    fn a_date_has_two_forms() {
        for (text, pdf, xml) in [
            (
                "D:20250417083015+02'00'",
                "D:20250417083015+02'00'",
                "2025-04-17T08:30:15+02:00",
            ),
            (
                "D:2024",
                "D:20240101000000+00'00'",
                "2024-01-01T00:00:00+00:00",
            ),
            (
                "20240229120000Z",
                "D:20240229120000+00'00'",
                "2024-02-29T12:00:00+00:00",
            ),
            (
                "D:20240229120000-0330",
                "D:20240229120000-03'30'",
                "2024-02-29T12:00:00-03:30",
            ),
            (
                "D:20240229120000-05",
                "D:20240229120000-05'00'",
                "2024-02-29T12:00:00-05:00",
            ),
        ] {
            let moment = Moment::read(text.as_bytes()).expect(text);
            assert_eq!(
                (moment.for_pdf().as_str(), moment.for_xml().as_str()),
                (pdf, xml)
            );
        }
        for text in [
            "",
            "D:",
            "yesterday",
            "D:20230229",
            "D:20241301",
            "D:202",
            "D:2024010125",
            "D:20240101120000*",
            "D:20240101120000+1",
            "D:20240101120000+é1",
        ] {
            assert_eq!(Moment::read(text.as_bytes()), None, "{text}");
        }
    }

    #[test]
    fn text_in_the_metadata_cannot_become_markup() {
        let metadata = Metadata {
            title: clean("a <b>\n & \u{1}c\n"),
            ..Metadata::default()
        };
        let xmp = String::from_utf8(metadata.xmp(Output::PdfA2)).unwrap();
        assert!(xmp.contains("a &lt;b&gt; &amp; c</rdf:li>"));
        assert!(xmp.contains("<pdfaid:part>2</pdfaid:part>"));
        let xmp = String::from_utf8(metadata.xmp(Output::Pdf)).unwrap();
        assert!(!xmp.contains("pdfaid:part"));
    }
}
