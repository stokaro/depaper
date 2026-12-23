//! The version of the API and the format that a client asks for in `Accept`.

use axum::http::header::ACCEPT;
use axum::http::{HeaderMap, StatusCode};

use super::Failure;

/// The versions differ in single fields. Compare with `<` to find out what a
/// client expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    V9,
    V10,
}

impl Version {
    pub const NEWEST: Self = Self::V10;

    pub fn number(self) -> &'static str {
        match self {
            Self::V9 => "9",
            Self::V10 => "10",
        }
    }

    fn from_number(number: &str) -> Option<Self> {
        let mut versions = [Self::V9, Self::V10].into_iter();
        versions.find(|version| version.number() == number)
    }
}

/// The offer of an endpoint whose answers can have any type.
pub(crate) const ANY: &str = "*/*";

/// One media type of the header, for example `application/json; version=9`.
struct Range {
    essence: String,
    version: Option<String>,
    quality: f32,
}

impl Range {
    fn parse(text: &str) -> Self {
        let mut parts = text.split(';');
        let essence = parts.next().unwrap_or_default().trim().to_lowercase();
        let (mut version, mut quality) = (None, 1.0);
        for part in parts {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let value = value.trim().trim_matches('"');
            match name.trim().to_lowercase().as_str() {
                "version" => version = Some(value.to_owned()),
                "q" => quality = value.parse().unwrap_or(1.0),
                _ => {}
            }
        }
        Self {
            essence,
            version,
            quality,
        }
    }

    /// An endpoint that sends stored files offers [`ANY`], because nobody knows
    /// their types before.
    fn matches(&self, media_type: &str) -> bool {
        if media_type == ANY {
            return true;
        }
        match self.essence.strip_suffix('*') {
            Some("*/") => true,
            Some(start) => start.ends_with('/') && media_type.starts_with(start),
            None => self.essence == media_type,
        }
    }

    /// `application/json` says more than `application/*`, and that more than
    /// `*/*`.
    fn precision(&self) -> usize {
        match self.essence.as_str() {
            "*/*" => 0,
            essence if essence.ends_with("/*") => 1,
            _ => 2,
        }
    }
}

fn ranges(headers: &HeaderMap) -> Option<Vec<Range>> {
    let mut headers = headers.get_all(ACCEPT).iter().peekable();
    headers.peek()?;
    let mut ranges: Vec<_> = headers
        .flat_map(|header| header.to_str().unwrap_or_default().split(','))
        .map(Range::parse)
        .filter(|range| range.quality > 0.0)
        .collect();
    let order = |range: &Range| (range.quality, range.precision());
    ranges.sort_by(|one, other| {
        let (one, other) = (order(one), order(other));
        other.0.total_cmp(&one.0).then(other.1.cmp(&one.1))
    });
    Some(ranges)
}

/// Chooses one of the media types that an endpoint offers, and the version.
/// Without the header, it is the first one.
pub(super) fn choose(
    headers: &HeaderMap,
    offered: &[&'static str],
) -> Result<(&'static str, Version), Failure> {
    let refuse = |detail: String| Err(Failure::Refused(StatusCode::NOT_ACCEPTABLE, detail.into()));
    let Some(ranges) = ranges(headers) else {
        return Ok((offered[0], Version::NEWEST));
    };
    let chosen = ranges.iter().find_map(|range| {
        let mut offered = offered.iter().copied();
        Some((range, offered.find(|offer| range.matches(offer))?))
    });
    let Some((range, media_type)) = chosen else {
        return refuse(format!(
            "The server can answer with {}.",
            offered.join(", ")
        ));
    };
    let version = match &range.version {
        None => Version::NEWEST,
        Some(number) => match Version::from_number(number) {
            Some(version) => version,
            None => return refuse("The server has the versions 9 and 10 of the API.".into()),
        },
    };
    Ok((media_type, version))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn choice(accept: &str) -> Option<(&'static str, Version)> {
        let headers = HeaderMap::from_iter([(ACCEPT, HeaderValue::from_str(accept).unwrap())]);
        choose(&headers, &["application/json", "text/html"]).ok()
    }

    #[test]
    fn a_client_chooses_the_version() {
        let json = "application/json";
        for (accept, version) in [
            ("application/json", Version::V10),
            ("application/json; version=9", Version::V9),
            ("application/json;version=\"9\"", Version::V9),
            ("Application/JSON; Version=10", Version::V10),
            ("*/*; version=9", Version::V9),
            ("application/*", Version::V10),
            // From a script in a browser, and from a browser itself.
            ("application/json, text/plain, */*", Version::V10),
            ("*/*, application/json; version=9", Version::V9),
        ] {
            assert_eq!(choice(accept), Some((json, version)), "{accept}");
        }
        let browser = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
        assert_eq!(choice(browser), Some(("text/html", Version::V10)));
        assert_eq!(
            choose(&HeaderMap::new(), &[json]).unwrap(),
            (json, Version::V10)
        );
    }

    #[test]
    fn everything_else_is_refused() {
        for accept in [
            "",
            "text/plain",
            "application/xml",
            "garbage",
            "application/json; q=0",
            "application/json; version=1",
            "application/json; version=8",
            "application/json; version=11",
            "application/json; version=x",
            "application/json; version=",
        ] {
            assert_eq!(choice(accept), None, "{accept}");
        }
    }
}
