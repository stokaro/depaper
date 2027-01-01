//! The types of values, and their syntax as text.

use std::fmt;
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_dates::Languages;
use depaper_search::Language;
use depaper_tasks::{NotASchedule, Schedule};
use jiff::tz::TimeZone;
use serde_json::Value as Json;
use url::Url;

/// A type that a setting can have.
pub(crate) trait Value: Sized {
    /// Whether an empty text means that the setting is not set. Compose files
    /// have such texts for a variable without a value.
    const EMPTY_IS_UNSET: bool = false;

    fn parse(text: &str) -> Result<Self, Refusal>;

    /// The text with an absolute path in the place of a relative one, for the
    /// types that are paths. A relative path begins in `folder`.
    fn beginning_in(_folder: &Path, _text: &str) -> Option<String> {
        None
    }

    /// How a message can show the value. The log hides these texts if the value
    /// comes from a secret file. There is nothing to hide if the type does it
    /// itself, or if no password can be such a value.
    fn shown(text: &str) -> Vec<String> {
        vec![text.into()]
    }
}

/// Why a text is not a value of the type. It is the end of a sentence that
/// starts with the name of the variable.
#[derive(Debug, PartialEq)]
pub(crate) enum Refusal {
    /// What the value must be. The message also shows the text, so this is
    /// only for types that a password cannot get into by a small mistake.
    Expected(String),
    /// The whole reason. The message does not show the text.
    Hidden(String),
}

impl Refusal {
    pub fn expected<T>(what: impl Into<String>) -> Result<T, Self> {
        Err(Self::Expected(what.into()))
    }

    fn hidden<T>(what: impl Into<String>) -> Result<T, Self> {
        Err(Self::Hidden(what.into()))
    }
}

impl Value for String {
    fn parse(text: &str) -> Result<Self, Refusal> {
        Ok(text.into())
    }
}

impl Value for bool {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match text.trim().to_lowercase().as_str() {
            "true" | "1" | "t" | "y" | "yes" => Ok(true),
            "false" | "0" | "f" | "n" | "no" => Ok(false),
            _ => Refusal::expected("true, 1, t, y or yes for on, or false, 0, f, n or no for off"),
        }
    }
}

macro_rules! whole_number {
    ($($type:ty)*) => {$(
        impl Value for $type {
            fn shown(_: &str) -> Vec<String> {
                vec![]
            }

            fn parse(text: &str) -> Result<Self, Refusal> {
                let range = if <$type>::MIN == 0 { " from 0" } else { "" };
                digits(text).parse().or_else(|_| Refusal::expected(format!("a whole number{range}")))
            }
        }
    )*};
}

whole_number!(i64 u32 u64);

/// The number of a user or a group.
pub(crate) struct Id(pub u32);

impl Value for Id {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match u32::parse(text)? {
            // Linux takes this number as "no change", so root would stay root.
            u32::MAX => Refusal::expected(format!("less than {}", u32::MAX)),
            id => Ok(Self(id)),
        }
    }
}

impl Value for NonZeroU32 {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let number = digits(text).parse();
        number.or_else(|_| {
            let most = NonZeroU32::MAX;
            Refusal::expected(format!("a whole number from 1 to {most}"))
        })
    }
}

impl Value for f64 {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match AnyNumber::parse(text)? {
            AnyNumber(number) if number.is_finite() => Ok(number),
            _ => Refusal::expected("a number"),
        }
    }
}

impl Value for Languages {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        Self::of_codes(text).or_else(|_| {
            Refusal::expected("codes of languages with + between them, for example en+de")
        })
    }
}

impl Value for Language {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let names: Vec<_> = Self::names().collect();
        Self::named(text).ok_or_else(|| unknown_choice(&names))
    }
}

/// A number, or a text such as `nan`.
pub(crate) struct AnyNumber(pub f64);

impl Value for AnyNumber {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let number = digits(text).parse().map(Self);
        number.or_else(|_| Refusal::expected("a number"))
    }
}

/// A number can have single underscores between its digits, as in `1_000_000`.
fn digits(text: &str) -> String {
    let text = text.trim();
    let is_digit = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_digit);
    let is_separator = |place: usize| {
        let bytes = text.as_bytes();
        let before = place.checked_sub(1).and_then(|before| bytes.get(before));
        is_digit(before) && is_digit(bytes.get(place + 1))
    };
    let letters = text.char_indices();
    let letters = letters.filter(|(place, letter)| *letter != '_' || !is_separator(*place));
    letters.map(|(_, letter)| letter).collect()
}

/// The number of a network port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Port(pub u16);

impl Value for Port {
    const EMPTY_IS_UNSET: bool = true;

    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match text.trim().parse() {
            Ok(port) => Ok(Self(port)),
            Err(_) => Refusal::expected("a port number from 0 to 65535"),
        }
    }
}

/// The value of `PAPERLESS_PORT`. For a service with the name `paperless`,
/// Kubernetes writes an address such as `tcp://10.0.0.5:8000` into it.
pub(crate) enum OwnPort {
    Port(u16),
    OfKubernetes,
}

impl Value for OwnPort {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let schemes = ["tcp://", "udp://", "sctp://"];
        if schemes.iter().any(|scheme| text.starts_with(scheme)) {
            return Ok(Self::OfKubernetes);
        }
        Port::parse(text).map(|Port(port)| Self::Port(port))
    }
}

impl Value for IpAddr {
    const EMPTY_IS_UNSET: bool = true;

    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let address = text.trim().parse();
        address.or_else(|_| Refusal::expected("an IP address, such as 0.0.0.0 or ::"))
    }
}

/// An empty list means all ports. Reject a bad entry instead of losing the limit.
impl Value for Vec<u16> {
    const EMPTY_IS_UNSET: bool = true;

    fn parse(text: &str) -> Result<Self, Refusal> {
        text.split(',')
            .map(|entry| match Port::parse(entry) {
                Ok(Port(number)) if number > 0 => Ok(number),
                _ => Refusal::expected("a comma-separated list of ports from 1 to 65535"),
            })
            .collect()
    }
}

/// A list, separated by commas.
impl Value for Vec<String> {
    fn shown(text: &str) -> Vec<String> {
        text.split(',').map(Into::into).collect()
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let items = text.split(',').map(str::trim);
        Ok(items
            .filter(|item| !item.is_empty())
            .map(Into::into)
            .collect())
    }
}

/// The languages of the text recognition, such as `deu+eng`.
pub(crate) struct LanguageCodes(pub String);

impl Value for LanguageCodes {
    /// The code of a language is no password, and a message names the ones that
    /// are not installed.
    fn shown(text: &str) -> Vec<String> {
        let mut shown: Vec<String> = text
            .split('+')
            .filter(|code| !is_language_code(code.trim()))
            .map(Into::into)
            .collect();
        if !shown.is_empty() {
            shown.push(text.into());
        }
        shown
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        Ok(Self(text.into()))
    }
}

/// Such as `eng`, `deu_latf` or `chi_sim_vert`.
fn is_language_code(text: &str) -> bool {
    let mut parts = text.split('_');
    let is_part = |part: &str, lengths: RangeInclusive<usize>| {
        lengths.contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_lowercase())
    };
    parts.next().is_some_and(|part| is_part(part, 3..=3))
        && parts.clone().count() <= 2
        && parts.all(|part| is_part(part, 3..=4))
}

/// An absolute path. It still has the links that somebody wrote.
pub(crate) struct AbsolutePath(pub PathBuf);

impl AbsolutePath {
    /// Follows the links as far as the path exists.
    pub fn resolve(&self) -> PathBuf {
        resolve(&self.0)
    }
}

impl Value for AbsolutePath {
    const EMPTY_IS_UNSET: bool = true;

    fn beginning_in(folder: &Path, text: &str) -> Option<String> {
        path_in(folder, text)
    }

    fn shown(text: &str) -> Vec<String> {
        shown_paths(text)
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match std::path::absolute(text) {
            Ok(path) => Ok(Self(path)),
            Err(_) => Refusal::hidden("must be a path"),
        }
    }
}

/// An absolute path without links.
impl Value for PathBuf {
    const EMPTY_IS_UNSET: bool = true;

    fn beginning_in(folder: &Path, text: &str) -> Option<String> {
        path_in(folder, text)
    }

    fn shown(text: &str) -> Vec<String> {
        shown_paths(text)
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        AbsolutePath::parse(text).map(|path| path.resolve())
    }
}

fn path_in(folder: &Path, text: &str) -> Option<String> {
    folder.join(text).into_os_string().into_string().ok()
}

/// The path as somebody wrote it, and with its links followed.
fn shown_paths(text: &str) -> Vec<String> {
    let path = AbsolutePath::parse(text).map(|path| [path.resolve(), path.0]);
    let paths = path.into_iter().flatten();
    paths.map(|path| path.display().to_string()).collect()
}

fn resolve(path: &Path) -> PathBuf {
    if let Ok(path) = path.canonicalize() {
        return path;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => resolve(parent).join(name),
        // The path ends with "..", below a directory that does not exist.
        _ => path.into(),
    }
}

/// A file that must exist at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExistingFile(pub PathBuf);

impl Value for ExistingFile {
    const EMPTY_IS_UNSET: bool = true;

    fn beginning_in(folder: &Path, text: &str) -> Option<String> {
        path_in(folder, text)
    }

    fn shown(text: &str) -> Vec<String> {
        shown_paths(text)
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let path = PathBuf::parse(text)?;
        if path.is_file() {
            Ok(Self(path))
        } else {
            Refusal::hidden("must be the path of a file that exists")
        }
    }
}

impl Value for TimeZone {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        TimeZone::get(text).or_else(|_| {
            Refusal::expected("a name from the IANA time zone database, such as Europe/Berlin")
        })
    }
}

impl Value for Schedule {
    fn parse(text: &str) -> Result<Self, Refusal> {
        let schedule = text.parse();
        schedule.or_else(|NotASchedule| {
            Refusal::expected("disable or a cron expression with five fields, such as 0 3 * * *")
        })
    }
}

/// An address with a protocol and a host. It can contain a password, so the
/// message does not show it.
impl Value for Url {
    const EMPTY_IS_UNSET: bool = true;

    fn parse(text: &str) -> Result<Self, Refusal> {
        match Url::parse(text.trim()) {
            Ok(url) if url.has_host() => Ok(url),
            _ => Refusal::hidden(
                "must be an address with protocol and host name, such as https://docs.example.com",
            ),
        }
    }
}

/// The path in front of all addresses of the server. It is empty, or it has a
/// slash at the start and none at the end, for example `/paperless`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BasePath(String);

/// The first parts of the addresses that Depaper has itself: the server, the
/// interface, and what the open tasks add. If a proxy removes a base path with
/// such a start, `/documents/5` has two meanings.
const OWN_ADDRESSES: [&str; 39] = [
    // The server.
    "accounts",
    "admin",
    "api",
    "assets",
    "favicon.ico",
    "healthz",
    "icon.svg",
    "icons",
    "index.html",
    "licenses",
    "logo",
    "manifest.webmanifest",
    "share",
    "static",
    "ws",
    // The interface. #52 has the list.
    "404",
    "asn",
    "attributes",
    "config",
    "correspondents",
    "customfields",
    "dashboard",
    "documentproperties",
    "documents",
    "documenttypes",
    "logs",
    "mail",
    "ocr-templates",
    "savedviews",
    "settings",
    "share-links",
    "signed-in",
    "storagepaths",
    "tags",
    "tasks",
    "trash",
    "usersgroups",
    "view",
    "workflows",
];

impl BasePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Value for BasePath {
    fn parse(text: &str) -> Result<Self, Refusal> {
        let path = text.trim().trim_matches('/');
        if path.is_empty() {
            return Ok(Self::default());
        }
        // The path gets into pages and headers, so it needs no quoting.
        let is_name = |name: &str| {
            let mut characters = name.chars();
            !["", ".", ".."].contains(&name)
                && characters.all(|one| one.is_ascii_alphanumeric() || "-._~".contains(one))
        };
        if !path.split('/').all(is_name) {
            return Refusal::expected(
                "a path such as /paperless, with letters, digits and the characters - . _ ~",
            );
        }
        let first = path.split('/').next().unwrap_or_default();
        if OWN_ADDRESSES.contains(&first) {
            return Refusal::expected(format!(
                "another path, for example /paperless, because /{first} is already the address \
                 of a part of Depaper"
            ));
        }
        Ok(Self(format!("/{path}")))
    }
}

/// The beginning of the names of all cookies.
pub(crate) struct CookiePrefix(pub String);

impl Value for CookiePrefix {
    fn parse(text: &str) -> Result<Self, Refusal> {
        let text = text.trim();
        let is_name = |one: char| one.is_ascii_alphanumeric() || "-_.".contains(one);
        match text.chars().all(is_name) {
            true => Ok(Self(text.into())),
            false => Refusal::expected("letters, digits and the characters - _ ."),
        }
    }
}

/// A text that is a JSON object.
#[derive(Debug)]
pub(crate) struct JsonObject(pub serde_json::Map<String, Json>);

impl Value for JsonObject {
    fn parse(text: &str) -> Result<Self, Refusal> {
        match json(text)? {
            Json::Object(object) => Ok(Self(object)),
            _ => Refusal::hidden("must be a JSON object"),
        }
    }
}

/// Keep the spelling since the first matching expression wins.
#[derive(Debug)]
pub(crate) struct TagMapping(pub String);

impl Value for TagMapping {
    fn parse(text: &str) -> Result<Self, Refusal> {
        match json(text)? {
            Json::Object(map) if map.values().all(Json::is_string) => Ok(Self(text.into())),
            _ => Refusal::hidden("must be a JSON object with text values"),
        }
    }
}

/// The text of any JSON value, or an empty text that means none.
#[derive(Debug)]
pub(crate) struct OptionalJson(pub String);

impl Value for OptionalJson {
    fn parse(text: &str) -> Result<Self, Refusal> {
        if !text.is_empty() {
            json(text)?;
        }
        Ok(Self(text.into()))
    }
}

/// A text that is a JSON array of texts.
#[derive(Debug, PartialEq)]
pub(crate) struct JsonTexts(pub Vec<String>);

impl Value for JsonTexts {
    fn parse(text: &str) -> Result<Self, Refusal> {
        serde_json::from_value(json(text)?).map_or_else(
            |_| Refusal::hidden("must be a JSON array of texts"),
            |texts| Ok(Self(texts)),
        )
    }
}

/// The message gives the position of a mistake and never a part of the text,
/// because the text can contain the secrets of sign-in providers.
fn json(text: &str) -> Result<Json, Refusal> {
    serde_json::from_str(text).or_else(|error| {
        Refusal::hidden(format!(
            "is not valid JSON, the mistake is in line {} at column {}",
            error.line(),
            error.column()
        ))
    })
}

/// Names from the parsers, including the old spellings for each value.
#[cfg(test)]
pub(crate) type Choices = &'static [(&'static str, &'static [&'static str])];

/// Defines a type with a fixed set of values. The message of a refusal lists
/// the first text of each value. The others are old names.
macro_rules! choice {
    (
        $(#[$attribute:meta])*
        $visibility:vis enum $name:ident { $($value:ident = $text:literal $(| $old:literal)*),* $(,)? }
    ) => {
        $(#[$attribute])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $visibility enum $name { $($value),* }

        #[cfg(test)]
        impl $name {
            pub(crate) const CHOICES: $crate::value::Choices = &[$(($text, &[$($old),*])),*];
        }

        impl $crate::value::Value for $name {
            fn shown(_: &str) -> Vec<String> {
                vec![]
            }

            fn parse(text: &str) -> Result<Self, $crate::value::Refusal> {
                match text {
                    $($text $(| $old)* => Ok(Self::$value),)*
                    _ => Err($crate::value::unknown_choice(&[$($text),*])),
                }
            }
        }
    };
}

pub(crate) use choice;

pub(crate) fn unknown_choice(allowed: &[&str]) -> Refusal {
    let list = match allowed {
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
        [] => String::new(),
    };
    Refusal::Expected(list)
}

choice! {
    pub(crate) enum RemoteMode {
        Always = "always",
        WorkflowOnly = "workflow_only",
    }
}

choice! {
    /// When the server reads the text of a document with OCR.
    pub enum OcrMode {
        Auto = "auto" | "skip" | "skip_noarchive",
        Redo = "redo",
        Force = "force",
        Off = "off",
    }
}

choice! {
    /// When a document gets an archive file.
    pub enum ArchiveFileGeneration {
        Auto = "auto",
        Always = "always",
        Never = "never",
    }
}

choice! {
    /// Which pages a mail gets, and in which order.
    pub enum MailLayout {
        HeaderFirst = "1",
        HtmlFirst = "2",
        OnlyHtml = "3",
        OnlyHeader = "4",
    }
}

choice! {
    /// The format of an archive file.
    pub enum OutputType {
        PdfA = "pdfa",
        Pdf = "pdf",
        PdfA1 = "pdfa-1",
        PdfA2 = "pdfa-2",
        PdfA3 = "pdfa-3",
    }
}

choice! {
    /// The colors of an archive file.
    pub enum ColorConversion {
        Rgb = "RGB",
        LeaveUnchanged = "LeaveColorUnchanged",
        DeviceIndependent = "UseDeviceIndependentColor",
        Gray = "Gray",
        Cmyk = "CMYK",
    }
}

choice! {
    /// What is cleaned: the picture for the text recognition (`Clean`), or the
    /// page of the archive file too (`CleanFinal`).
    pub enum Cleaning {
        Clean = "clean",
        CleanFinal = "clean-final",
        None = "none",
    }
}

choice! {
    /// The database system.
    pub(crate) enum Engine {
        Sqlite = "sqlite",
        Postgres = "postgresql",
        MariaDb = "mariadb",
    }
}

/// The key that signs data which leaves the server. It does not appear in
/// debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey(String);

impl SecretKey {
    /// The key itself. It must not get into a log or a message.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

impl Value for SecretKey {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match text.trim() {
            "" | "change-me" => Refusal::hidden(
                "is empty or the example \"change-me\"; set it to a long random text that nobody \
                 else knows, for example the output of `openssl rand -hex 32`",
            ),
            _ => Ok(Self(text.into())),
        }
    }
}

/// How often something is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub count: u32,
    pub period: Duration,
}

impl Value for Rate {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        let seconds = |period| match period {
            "s" | "sec" | "second" => Some(1),
            "m" | "min" | "minute" => Some(60),
            "h" | "hour" => Some(60 * 60),
            "d" | "day" => Some(24 * 60 * 60),
            _ => None,
        };
        text.split_once('/')
            .and_then(|(count, period)| {
                Some(Self {
                    count: count.trim().parse().ok()?,
                    period: Duration::from_secs(seconds(period.trim())?),
                })
            })
            .map_or_else(
                || Refusal::expected("a number and sec, min, hour or day, such as 5/min"),
                Ok,
            )
    }
}

/// A request header, and the value that means that the client uses HTTPS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpsHeader {
    pub name: String,
    pub value: String,
}

impl Value for HttpsHeader {
    fn parse(text: &str) -> Result<Self, Refusal> {
        match serde_json::from_value::<[String; 2]>(json(text)?) {
            Ok([name, value]) => Ok(Self { name, value }),
            Err(_) => Refusal::hidden(
                "must be a JSON array of two texts, such as [\"HTTP_X_FORWARDED_PROTO\", \"https\"]",
            ),
        }
    }
}
