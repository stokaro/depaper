//! The address of the client, and the address of the server that the client
//! sees. A proxy between them changes both.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::uri::Authority;
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, header::HOST};
use depaper_config::{Proxy, Url};

/// What the settings say about the proxies.
#[derive(Clone, Debug)]
pub(crate) struct Addresses {
    proxies: Vec<IpAddr>,
    /// Whether the setting has a list, also one without a correct address.
    has_list: bool,
    /// How many addresses at the end of `X-Forwarded-For` come from us.
    count: usize,
    client_header: Option<HeaderName>,
    https_header: Option<(HeaderName, String)>,
    use_forwarded_host: bool,
    use_forwarded_port: bool,
    trusted_origins: Vec<String>,
}

/// Where a request comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Client {
    /// The best that is known. It is nothing if a trusted proxy does not tell
    /// the address.
    pub address: Option<IpAddr>,
    /// The address to count requests by. A client cannot choose it.
    pub to_count: Option<IpAddr>,
}

impl Addresses {
    pub fn new(proxy: &Proxy) -> Self {
        // The settings use the names of variables, such as `HTTP_X_REAL_IP`.
        let header = |name: &str| {
            let name = name.strip_prefix("HTTP_").unwrap_or(name).replace('_', "-");
            let header = HeaderName::try_from(name.as_str());
            if header.is_err() {
                tracing::warn!("the settings name a header `{name}` that is not possible");
            }
            header.ok()
        };
        let parse = |address: &String| {
            let parsed = address.trim().parse::<IpAddr>();
            if parsed.is_err() {
                tracing::warn!(
                    "PAPERLESS_TRUSTED_PROXIES has `{address}`, which is not an IP address; \
                     this entry has no effect"
                );
            }
            parsed.ok().map(|address| address.to_canonical())
        };
        let has_list = !proxy.trusted_proxies.is_empty();
        if !has_list && proxy.trusted_proxy_count.is_some_and(|count| count > 0) {
            tracing::warn!(
                "PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT has no effect without the IP addresses \
                 of the proxies in PAPERLESS_TRUSTED_PROXIES"
            );
        }
        let own = proxy
            .url
            .iter()
            .map(|url| url.origin().ascii_serialization());
        Self {
            proxies: proxy.trusted_proxies.iter().filter_map(parse).collect(),
            has_list,
            count: match proxy.trusted_proxy_count {
                Some(count) => usize::try_from(count).unwrap_or(usize::MAX),
                None => proxy.trusted_proxies.len(),
            },
            client_header: proxy.client_address_header.as_deref().and_then(header),
            https_header: proxy
                .https_header
                .as_ref()
                .and_then(|https| Some((header(&https.name)?, https.value.clone()))),
            use_forwarded_host: proxy.use_forwarded_host,
            use_forwarded_port: proxy.use_forwarded_port,
            trusted_origins: own.chain(proxy.csrf_trusted_origins.clone()).collect(),
        }
    }

    pub fn client(&self, headers: &HeaderMap, extensions: &Extensions) -> Client {
        let connection = extensions.get::<ConnectInfo<SocketAddr>>();
        let connection = connection.map(|address| address.0.ip().to_canonical());
        let is_proxy = connection.is_some_and(|address| self.proxies.contains(&address));
        let direct = Client {
            address: connection,
            to_count: connection,
        };
        // Without a list, nobody knows whether the connection comes from the
        // proxy. So the address from the header is good enough for the log alone.
        if let Some(name) = &self.client_header
            && (is_proxy || !self.has_list)
        {
            // A proxy that keeps the header of the client next to its own does
            // not tell the address.
            let mut values = headers.get_all(name).iter();
            let value = values.next().filter(|_| values.next().is_none());
            let address = value.and_then(|value| address(value.to_str().ok()?));
            let trusted = address.filter(|_| is_proxy);
            return Client {
                address,
                to_count: trusted.or(connection),
            };
        }
        if !is_proxy || self.count == 0 || self.client_header.is_some() {
            return direct;
        }
        let forwarded = headers.get_all("x-forwarded-for").iter();
        let forwarded: Vec<_> = forwarded
            .flat_map(|value| value.to_str().unwrap_or_default().split(','))
            .collect();
        let place = forwarded.len().checked_sub(self.count);
        let address = place.and_then(|place| address(forwarded[place]));
        Client {
            address,
            to_count: address.or(connection),
        }
    }

    /// The address of this server without a path, for example
    /// `https://docs.example.com`. It is nothing if the request has no correct
    /// host.
    pub fn origin(&self, headers: &HeaderMap) -> Option<String> {
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let is_https = self.https_header.as_ref().is_some_and(|(name, value)| {
            let given = headers.get(name).and_then(|given| given.to_str().ok());
            given.is_some_and(|given| {
                // Each proxy adds a value. The first one is next to the client.
                let first = given.split(',').next().unwrap_or_default();
                first.trim() == value
            })
        });
        let scheme = if is_https { "https" } else { "http" };
        let forwarded = header("x-forwarded-host").filter(|_| self.use_forwarded_host);
        let host = forwarded.or_else(|| headers.get(HOST).and_then(|host| host.to_str().ok()))?;
        let host = Authority::try_from(host.trim()).ok()?;
        if host.as_str().contains('@') {
            return None;
        }
        let port = header("x-forwarded-port").filter(|_| self.use_forwarded_port);
        Some(
            match port.and_then(|port| port.trim().parse::<u16>().ok()) {
                Some(port) => {
                    let usual = if is_https { 443 } else { 80 };
                    match port == usual {
                        true => format!("{scheme}://{}", host.host()),
                        false => format!("{scheme}://{}:{port}", host.host()),
                    }
                }
                None => format!("{scheme}://{host}"),
            },
        )
    }

    /// Whether a page of this origin may change something with the session of
    /// its visitor.
    pub fn is_trusted_origin(&self, origin: &HeaderValue, headers: &HeaderMap) -> bool {
        let Some(origin) = origin
            .to_str()
            .ok()
            .and_then(|origin| Url::parse(origin).ok())
        else {
            return false;
        };
        let is_same =
            |other: &str| Url::parse(other).is_ok_and(|url| url.origin() == origin.origin());
        // `https://*.example.com` stands for each subdomain.
        let is_subdomain = |pattern: &str| {
            let Some((scheme, domain)) = pattern.split_once("://*") else {
                return false;
            };
            let (domain, port) = match domain.rsplit_once(':') {
                Some((domain, port)) => (domain, port.parse().ok()),
                None => (domain, None),
            };
            let host = origin.host_str().unwrap_or_default();
            scheme == origin.scheme() && port == origin.port() && host.ends_with(domain)
        };
        self.origin(headers).is_some_and(|own| is_same(&own))
            || self
                .trusted_origins
                .iter()
                .any(|trusted| is_same(trusted) || is_subdomain(trusted))
    }
}

/// An address from a header. Some proxies add the port.
fn address(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    let address = text.parse::<IpAddr>().ok();
    let address = address.or_else(|| Some(text.parse::<SocketAddr>().ok()?.ip()));
    address.map(|address| address.to_canonical())
}

/// Whether the address is one of the internet. The others are in a home
/// network or on this computer.
pub(crate) fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let [a, b, c, _] = address.octets();
            let is_special = address.is_private()
                || address.is_loopback()
                || address.is_link_local()
                || address.is_documentation()
                || address.is_multicast();
            // 100.64.0.0/10 is between a provider and its customers.
            !is_special
                && a != 0
                && a < 240
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && (18..20).contains(&b))
                && [a, b, c] != [192, 0, 0]
        }
        IpAddr::V6(address) => {
            let is_documentation = address.segments()[..2] == [0x2001, 0xdb8];
            !(address.is_loopback()
                || address.is_unspecified()
                || address.is_unique_local()
                || address.is_unicast_link_local()
                || address.is_multicast()
                || is_documentation)
        }
    }
}

#[cfg(test)]
mod tests {
    use depaper_config::HttpsHeader;

    use super::*;
    use crate::password::random_password;

    fn proxy() -> Proxy {
        let loaded =
            depaper_config::load([("PAPERLESS_SECRET_KEY".into(), random_password().into())]);
        loaded.settings.unwrap().proxy
    }

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let pairs = pairs.iter();
        let pairs = pairs.map(|(name, value)| {
            (
                HeaderName::from_static(name),
                HeaderValue::from_static(value),
            )
        });
        pairs.collect()
    }

    fn client(proxy: &Proxy, connection: &str, pairs: &[(&'static str, &'static str)]) -> Client {
        let mut extensions = Extensions::new();
        extensions.insert(ConnectInfo(SocketAddr::new(connection.parse().unwrap(), 1)));
        Addresses::new(proxy).client(&headers(pairs), &extensions)
    }

    fn ip(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    #[test]
    fn a_client_cannot_choose_its_address() {
        let forged = [("x-forwarded-for", "8.8.8.8")];
        let none = client(&proxy(), "10.0.0.1", &forged);
        assert_eq!(
            (none.address, none.to_count),
            (ip("10.0.0.1"), ip("10.0.0.1"))
        );

        let mut one = proxy();
        one.trusted_proxies = vec!["10.0.0.1".into()];
        // The proxy adds the address on the right.
        let both = [("x-forwarded-for", "8.8.8.8, 9.9.9.9")];
        assert_eq!(client(&one, "10.0.0.1", &both).address, ip("9.9.9.9"));
        assert_eq!(
            client(&one, "::ffff:10.0.0.1", &both).address,
            ip("9.9.9.9")
        );
        // Somebody who connects past the proxy.
        assert_eq!(client(&one, "10.0.0.2", &both).address, ip("10.0.0.2"));
        // A proxy that does not tell the address.
        for useless in [&[][..], &[("x-forwarded-for", "unknown")]] {
            let unknown = client(&one, "10.0.0.1", useless);
            assert_eq!((unknown.address, unknown.to_count), (None, ip("10.0.0.1")));
        }

        let mut two = proxy();
        two.trusted_proxy_count = Some(2);
        // The count alone does not say who the proxy is.
        assert_eq!(client(&two, "10.0.0.1", &both).address, ip("10.0.0.1"));
        two.trusted_proxies = vec!["10.0.0.1".into()];
        assert_eq!(client(&two, "10.0.0.1", &both).address, ip("8.8.8.8"));
        let port = [("x-forwarded-for", "[2001:4860::1]:443,10.0.0.9")];
        assert_eq!(client(&two, "10.0.0.1", &port).address, ip("2001:4860::1"));

        let mut named = proxy();
        named.client_address_header = Some("HTTP_CF_CONNECTING_IP".into());
        let header = [("cf-connecting-ip", "8.8.8.8")];
        let direct = Client {
            address: ip("10.0.0.1"),
            to_count: ip("10.0.0.1"),
        };
        let from_header = Client {
            address: ip("8.8.8.8"),
            ..direct
        };
        assert_eq!(client(&named, "10.0.0.1", &header), from_header);
        let trusted = Client {
            address: ip("8.8.8.8"),
            to_count: ip("8.8.8.8"),
        };
        for (list, expected) in [("cdn", direct), ("10.0.0.2", direct), ("10.0.0.1", trusted)] {
            named.trusted_proxies = vec![list.into()];
            assert_eq!(client(&named, "10.0.0.1", &header), expected, "{list}");
        }
        let forged = [("cf-connecting-ip", "9.9.9.9"), header[0]];
        let unknown = Client {
            address: None,
            to_count: ip("10.0.0.1"),
        };
        for useless in [&[][..], &forged] {
            assert_eq!(client(&named, "10.0.0.1", useless), unknown);
        }
    }

    #[test]
    fn links_begin_with_the_public_address() {
        let request = headers(&[
            ("host", "depaper:8000"),
            ("x-forwarded-host", "docs.example.com"),
            ("x-forwarded-port", "8443"),
            ("x-forwarded-proto", "https"),
        ]);
        let origin = |proxy: &Proxy| Addresses::new(proxy).origin(&request).unwrap();
        let mut proxy = proxy();
        assert_eq!(origin(&proxy), "http://depaper:8000");
        proxy.https_header = Some(HttpsHeader {
            name: "HTTP_X_FORWARDED_PROTO".into(),
            value: "https".into(),
        });
        assert_eq!(origin(&proxy), "https://depaper:8000");
        proxy.use_forwarded_host = true;
        assert_eq!(origin(&proxy), "https://docs.example.com");
        proxy.use_forwarded_port = true;
        assert_eq!(origin(&proxy), "https://docs.example.com:8443");
        for wrong in ["", "a/b", "user@host", "a b"] {
            let headers = headers(&[("host", wrong)]);
            assert_eq!(Addresses::new(&proxy).origin(&headers), None, "{wrong}");
        }
    }

    #[test]
    fn only_known_origins_can_use_a_session() {
        let mut proxy = proxy();
        proxy.url = Some(Url::parse("https://docs.example.com").unwrap());
        proxy.csrf_trusted_origins =
            vec!["https://*.example.net".into(), "http://10.0.0.5:81".into()];
        let addresses = Addresses::new(&proxy);
        let own = headers(&[("host", "Depaper:8000")]);
        let trusts = |origin| addresses.is_trusted_origin(&HeaderValue::from_static(origin), &own);
        for good in [
            "http://depaper:8000",
            "https://docs.example.com",
            "https://a.example.net",
            "http://10.0.0.5:81",
        ] {
            assert!(trusts(good), "{good}");
        }
        for wrong in [
            "null",
            "",
            "https://depaper:8000",
            "http://depaper",
            "http://docs.example.com",
            "https://example.net",
            "https://evilexample.net",
            "http://a.example.net",
            "https://a.example.net:444",
            "http://evil.test",
        ] {
            assert!(!trusts(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_home_network_is_not_public() {
        for private in [
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in [
            "8.8.8.8",
            "100.128.0.1",
            "172.32.0.1",
            "2001:4860:4860::8888",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }
}
