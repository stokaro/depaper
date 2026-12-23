//! Lines in the log about requests that do not fit the settings. Everybody can
//! send such requests. So the number of lines has a limit, and a text from a
//! request stays in its line.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use axum::http::HeaderValue;
use depaper_config::Rate;

use crate::limit::{self, Limit};

/// For each kind of line. An administrator who tries a setting sees the line,
/// also while programs search the internet for servers.
const LINES: Rate = Rate {
    count: 20,
    period: Duration::from_secs(60),
};

/// How many addresses get a line of their own, for each kind of line.
const MOST_ADDRESSES: usize = 100;

/// How much of a text from a request is in the line.
const LONGEST: usize = 200;

#[derive(Debug)]
pub(crate) struct Notices {
    refused: Limit<&'static str>,
    unknown_proxies: Addresses,
    listed_visitors: Addresses,
    second_proxies: Addresses,
}

/// The addresses that have a line already.
#[derive(Debug, Default)]
struct Addresses(Mutex<HashSet<IpAddr>>);

impl Addresses {
    /// The end of the line for a new address, and nothing if it gets no line.
    fn add(&self, address: IpAddr) -> Option<&'static str> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let is_new = known.len() < MOST_ADDRESSES && known.insert(limit::network(address));
        is_new.then_some(match known.len() {
            MOST_ADDRESSES => "; other addresses get no line until the next start",
            _ => "",
        })
    }
}

impl Notices {
    pub fn new() -> Self {
        Self {
            refused: Limit::new(LINES),
            unknown_proxies: Addresses::default(),
            listed_visitors: Addresses::default(),
            second_proxies: Addresses::default(),
        }
    }

    /// A header with the address of the client comes from an address that is
    /// not in the list of the proxies.
    pub fn unknown_proxy(&self, address: IpAddr, header: &str) {
        if let Some(line) = self.unknown_proxy_line(address, header) {
            tracing::warn!("{line}");
        }
    }

    fn unknown_proxy_line(&self, address: IpAddr, header: &str) -> Option<String> {
        let end = self.unknown_proxies.add(address)?;
        Some(format!(
            "`{address}` sends the header {header}, which has no effect, because \
             PAPERLESS_TRUSTED_PROXIES does not have this address; add it if it belongs to your \
             proxy{end}"
        ))
    }

    /// The list of the proxies has the address, but no more entry for another
    /// proxy, so it counts as the one of the client.
    pub fn listed_visitor(&self, address: IpAddr) {
        if let Some(line) = self.listed_visitor_line(address) {
            tracing::warn!("{line}");
        }
    }

    fn listed_visitor_line(&self, address: IpAddr) -> Option<String> {
        let end = self.listed_visitors.add(address)?;
        Some(format!(
            "Depaper takes `{address}` for the address of a visitor, although it is in \
             PAPERLESS_TRUSTED_PROXIES, so all visitors behind it count as one; set \
             PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT to the number of your proxies{end}"
        ))
    }

    /// An entry of the list explains one more address, so the one that it sends
    /// counts. This is wrong if the address belongs to a visitor, or to a
    /// gateway that hides the visitors.
    pub fn second_proxy(&self, address: IpAddr) {
        if let Some(line) = self.second_proxy_line(address) {
            tracing::warn!("{line}");
        }
    }

    fn second_proxy_line(&self, address: IpAddr) -> Option<String> {
        let end = self.second_proxies.add(address)?;
        Some(format!(
            "Depaper takes `{address}` for a second proxy and believes the address that it \
             sends; if you have only one, set PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT=1, and \
             otherwise set it to the number of your proxies{end}"
        ))
    }

    /// `seen` is the value of the header, if the request has one.
    pub fn refused_host(&self, header: &str, seen: Option<&HeaderValue>) {
        if self.refused.count("host").is_ok() {
            tracing::warn!("{}", refused_host(header, seen));
        }
    }

    /// `own` is the address of this server, as Depaper sees it.
    pub fn refused_origin(&self, origin: &HeaderValue, own: Option<&str>) {
        if self.refused.count("origin").is_ok() {
            tracing::warn!("{}", refused_origin(origin, own));
        }
    }
}

fn refused_host(header: &str, seen: Option<&HeaderValue>) -> String {
    let Some(seen) = seen else {
        return format!("refused a request without the header {header}");
    };
    format!(
        "refused a request with {} in the header {header}; if this is a name of this server, add \
         it to PAPERLESS_ALLOWED_HOSTS",
        quoted(seen.as_bytes())
    )
}

fn refused_origin(origin: &HeaderValue, own: Option<&str>) -> String {
    format!(
        "refused a change from a page of {}, because Depaper sees its own address as {}; if \
         both are this server, set PAPERLESS_URL to the public address, or check \
         PAPERLESS_PROXY_SSL_HEADER",
        quoted(origin.as_bytes()),
        quoted(own.unwrap_or_default().as_bytes())
    )
}

/// The start of a value from a request.
fn quoted(value: &[u8]) -> String {
    let text = String::from_utf8_lossy(value);
    let start: String = text.chars().take(LONGEST).collect();
    escaped(&start)
}

/// Escapes line breaks and everything else that a terminal does not show as it
/// is. The backtick becomes `_`, because a filter such as fail2ban finds a
/// failed sign-in by its backticks, and blocks the address between them.
pub(crate) fn escaped(text: &str) -> String {
    format!("{:?}", text.replace('`', "_"))
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    #[test]
    fn each_unknown_address_gets_one_line() {
        let notices = Notices::new();
        let line = |address: &str| {
            let address = address.parse().unwrap();
            notices.unknown_proxy_line(address, "x-forwarded-for")
        };
        let first = line("10.0.0.1").unwrap();
        assert!(first.contains("`10.0.0.1` sends the header x-forwarded-for"));
        assert!(!first.contains("next start"), "{first}");
        assert_eq!(line("10.0.0.1"), None);
        assert!(line("10.0.0.2").is_some());
        // Somebody with a whole network of IPv6 cannot take all the lines.
        assert!(line("2001:db8::1").unwrap().contains("`2001:db8::1`"));
        assert_eq!(line("2001:db8::2"), None);

        let numbers = 0..10_000_u32;
        let addresses = numbers.map(|number| Ipv4Addr::from(number << 8).to_string());
        let lines: Vec<_> = addresses.filter_map(|address| line(&address)).collect();
        assert_eq!(lines.len(), MOST_ADDRESSES - 3);
        assert!(lines.last().unwrap().contains("next start"));
        let known = notices.unknown_proxies.0.lock().unwrap().len();
        assert_eq!(known, MOST_ADDRESSES);
        assert_eq!(line("10.0.0.3"), None);

        // The other kinds of lines have their own limits.
        let address = "172.18.0.1".parse().unwrap();
        let listed = || notices.listed_visitor_line(address);
        assert!(listed().unwrap().contains("takes `172.18.0.1` for the"));
        assert_eq!(listed(), None);
        let second = || notices.second_proxy_line(address);
        assert!(
            second()
                .unwrap()
                .contains("takes `172.18.0.1` for a second")
        );
        assert_eq!(second(), None);
    }

    #[test]
    fn a_text_of_a_visitor_stays_in_its_line() {
        assert_eq!(quoted(b"evil.test"), r#""evil.test""#);
        assert_eq!(quoted(b"a\" `b`\n"), r#""a\" _b_\n""#);
        // The line breaks of Unicode, a command for the terminal, a change of
        // the direction, and no text at all.
        let strange = "a\u{85}\u{2028}\u{9b}31m\u{202e}\t";
        let expected = r#""a\u{85}\u{2028}\u{9b}31m\u{202e}\t""#;
        assert_eq!(quoted(strange.as_bytes()), expected);
        assert_eq!(quoted(b"\xff"), "\"\u{fffd}\"");
        assert_eq!(quoted(&[b'x'; 5000]).len(), LONGEST + 2);
    }

    #[test]
    fn a_line_says_what_depaper_has_seen() {
        let value = HeaderValue::from_static;
        let line = refused_host("host", Some(&value("evil.test")));
        assert!(line.contains(r#""evil.test" in the header host"#), "{line}");
        let line = refused_host("host", None);
        assert!(line.contains("without the header host"), "{line}");
        let line = refused_origin(&value("https://a.test"), Some("http://a.test"));
        assert!(line.contains(r#"a page of "https://a.test""#), "{line}");
        assert!(line.contains(r#"address as "http://a.test""#), "{line}");
    }
}
