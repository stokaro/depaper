//! The address of the client, and the address of the server that the client
//! sees. A proxy between them changes both, and this is the only place that
//! decides which header counts.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::uri::Authority;
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, header::HOST};
use depaper_config::{Proxy, Url};

/// What the settings say about the proxies and the names of the server.
#[derive(Clone, Debug)]
pub(crate) struct Addresses {
    proxies: Vec<Network>,
    /// Whether the setting has a list, also one without a correct address.
    has_list: bool,
    /// How many addresses at the end of `X-Forwarded-For` come from us.
    count: usize,
    client_header: Option<HeaderName>,
    https_header: Option<(HeaderName, String)>,
    use_forwarded_host: bool,
    use_forwarded_port: bool,
    /// Without a list, every name is fine.
    hosts: Option<Vec<String>>,
    /// Origins whose pages may change something with a session.
    trusted_origins: Vec<String>,
    /// Origins whose scripts may read answers.
    readers: Vec<Url>,
}

/// What a request says about its client and about this server, after the
/// decision which headers count. Each request has one, see `front.rs`.
#[derive(Clone, Debug)]
pub(crate) struct Visit {
    pub client: Client,
    /// The address of this server without a path, as the client uses it, for
    /// example `https://docs.example.com`. It is nothing if the request has no
    /// correct host.
    pub origin: Option<Url>,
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

impl Visit {
    /// The address of this server for the start of a link.
    pub fn origin(&self) -> Option<String> {
        let origin = self.origin.as_ref()?;
        Some(origin.origin().ascii_serialization())
    }

    /// The name of the server without the port.
    fn host(&self) -> Option<&str> {
        let host = self.origin.as_ref()?.host_str()?;
        Some(host.strip_suffix('.').unwrap_or(host))
    }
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
        let parse = |entry: &String| {
            let network = Network::parse(entry);
            if network.is_none() {
                tracing::warn!(
                    "PAPERLESS_TRUSTED_PROXIES has `{entry}`, which is not an IP address or a \
                     network such as 172.16.0.0/12; this entry has no effect"
                );
            }
            network
        };
        let has_list = !proxy.trusted_proxies.is_empty();
        let proxies: Vec<_> = proxy.trusted_proxies.iter().filter_map(parse).collect();
        if !has_list && proxy.trusted_proxy_count.is_some_and(|count| count > 0) {
            tracing::warn!(
                "PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT has no effect without the IP addresses \
                 of the proxies in PAPERLESS_TRUSTED_PROXIES"
            );
        }
        let uses_header =
            proxy.use_forwarded_host || proxy.use_forwarded_port || proxy.https_header.is_some();
        if proxies.is_empty() && uses_header {
            tracing::warn!(
                "Depaper believes the headers of a proxy from everybody who can connect to it; \
                 set PAPERLESS_TRUSTED_PROXIES to the IP addresses of your proxies"
            );
        }
        let own = proxy
            .url
            .iter()
            .map(|url| url.origin().ascii_serialization());
        Self {
            proxies,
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
            hosts: hosts(proxy),
            trusted_origins: own.chain(proxy.csrf_trusted_origins.clone()).collect(),
            readers: readers(proxy),
        }
    }

    pub fn visit(&self, headers: &HeaderMap, extensions: &Extensions) -> Visit {
        let connection = extensions.get::<ConnectInfo<SocketAddr>>();
        let connection = connection.map(|address| address.0.ip().to_canonical());
        let is_proxy = connection.is_some_and(|address| {
            let mut proxies = self.proxies.iter();
            proxies.any(|proxy| proxy.contains(address))
        });
        Visit {
            client: self.client(headers, connection, is_proxy),
            // Without a correct list, the setting that names a header is the
            // only word about the proxies. Installations of the reference work
            // that way, and a forged header changes only what its sender gets.
            origin: self.origin(headers, is_proxy || self.proxies.is_empty()),
        }
    }

    fn client(&self, headers: &HeaderMap, connection: Option<IpAddr>, is_proxy: bool) -> Client {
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

    fn origin(&self, headers: &HeaderMap, believes_proxy: bool) -> Option<Url> {
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let forwarded =
            |name: &str, is_used: bool| header(name).filter(|_| is_used && believes_proxy);
        let is_https = self.https_header.as_ref().is_some_and(|(name, value)| {
            // Each proxy adds a value. The first one is next to the client.
            let given = forwarded(name.as_str(), true);
            let first = given.and_then(|given| given.split(',').next());
            first.is_some_and(|first| first.trim() == value)
        });
        let scheme = if is_https { "https" } else { "http" };
        let host = forwarded("x-forwarded-host", self.use_forwarded_host);
        let host = host.or_else(|| header(HOST.as_str()))?;
        let host = Authority::try_from(host.trim()).ok()?;
        if host.as_str().contains('@') || host.host().is_empty() {
            return None;
        }
        let mut origin = Url::parse(&format!("{scheme}://{host}/")).ok()?;
        // A port that the client has written into the address is the right one.
        if host.port().is_none()
            && let Some(port) = forwarded("x-forwarded-port", self.use_forwarded_port)
            && let Ok(port) = port.trim().parse()
        {
            origin.set_port(Some(port)).ok()?;
        }
        Some(origin)
    }

    /// Whether the server answers under this name.
    pub fn knows_host(&self, visit: &Visit) -> bool {
        let Some(host) = visit.host() else {
            return false;
        };
        let Some(hosts) = &self.hosts else {
            return true;
        };
        hosts.iter().any(|known| match known.strip_prefix('.') {
            Some(domain) => host == domain || host.ends_with(known.as_str()),
            None => known == "*" || known == host,
        })
    }

    /// Whether an administrator has named this host. A name that is only not
    /// forbidden does not count.
    pub fn names_host(&self, host: &str) -> bool {
        let mut hosts = self.hosts.iter().flatten().filter(|known| *known != "*");
        hosts.any(|known| match known.strip_prefix('.') {
            Some(domain) => host == domain || host.ends_with(known.as_str()),
            None => known == host,
        })
    }

    /// Whether scripts of this origin may read the answers.
    pub fn is_reader(&self, origin: &HeaderValue) -> bool {
        let origin = origin.to_str().ok().and_then(|text| Url::parse(text).ok());
        origin.is_some_and(|origin| {
            let mut readers = self.readers.iter();
            origin.has_host() && readers.any(|reader| reader.origin() == origin.origin())
        })
    }

    /// Whether a page of this origin may change something with the session of
    /// its visitor.
    pub fn is_trusted_origin(&self, origin: &HeaderValue, visit: &Visit) -> bool {
        let Some(origin) = origin
            .to_str()
            .ok()
            .and_then(|origin| Url::parse(origin).ok())
            .filter(Url::has_host)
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
        let own = visit.origin.as_ref();
        own.is_some_and(|own| own.origin() == origin.origin())
            || self
                .trusted_origins
                .iter()
                .any(|trusted| is_same(trusted) || is_subdomain(trusted))
    }
}

/// The names that the server answers to, or nothing if every name is fine.
fn hosts(proxy: &Proxy) -> Option<Vec<String>> {
    if proxy.allowed_hosts.is_none() && proxy.url.is_none() {
        tracing::warn!(
            "Depaper answers under every host name; set PAPERLESS_URL to the public address, or \
             PAPERLESS_ALLOWED_HOSTS to the names of this server"
        );
        return None;
    }
    let listed = proxy.allowed_hosts.iter().flatten().map(|host| {
        let host = host.to_lowercase();
        let is_name = host.starts_with('[') || !host.contains([':', '/']);
        if !is_name {
            tracing::warn!(
                "PAPERLESS_ALLOWED_HOSTS has `{host}`, but an entry is a name without a protocol \
                 and a port; this entry has no effect"
            );
        }
        host.strip_suffix('.').unwrap_or(&host).to_owned()
    });
    let own = proxy.url.as_ref().and_then(Url::host_str);
    let this_computer = ["localhost", "127.0.0.1", "[::1]"];
    let more = own.into_iter().chain(this_computer).map(str::to_owned);
    Some(listed.chain(more).collect())
}

fn readers(proxy: &Proxy) -> Vec<Url> {
    let parse = |entry: &String| {
        let url = Url::parse(entry).ok().filter(Url::has_host);
        if url.is_none() {
            tracing::warn!(
                "PAPERLESS_CORS_ALLOWED_HOSTS has `{entry}`, but an entry is an address such as \
                 https://app.example.com; this entry has no effect"
            );
        }
        url
    };
    let listed = proxy.cors_allowed_origins.iter().filter_map(parse);
    listed.chain(proxy.url.clone()).collect()
}

/// One address, or all addresses with the same beginning.
#[derive(Clone, Copy, Debug)]
struct Network {
    address: IpAddr,
    /// How many bits of the address count.
    length: u32,
}

impl Network {
    fn parse(text: &str) -> Option<Self> {
        let (address, length) = match text.split_once('/') {
            Some((address, length)) => (address, Some(length.trim().parse().ok()?)),
            None => (text, None),
        };
        let address: IpAddr = address.trim().parse().ok()?;
        let all: u32 = if address.is_ipv4() { 32 } else { 128 };
        let length = length.unwrap_or(all);
        // `::ffff:10.0.0.1` is an address of IPv4.
        let canonical = address.to_canonical();
        let length = match canonical.is_ipv4() && address.is_ipv6() {
            true => length.checked_sub(96)?,
            false => length,
        };
        (length <= all).then_some(Self {
            address: canonical,
            length,
        })
    }

    fn contains(self, address: IpAddr) -> bool {
        let different = match (self.address, address) {
            (IpAddr::V4(one), IpAddr::V4(other)) => {
                (one.to_bits() ^ other.to_bits()).leading_zeros()
            }
            (IpAddr::V6(one), IpAddr::V6(other)) => {
                (one.to_bits() ^ other.to_bits()).leading_zeros()
            }
            _ => return false,
        };
        different >= self.length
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
        let visit = Addresses::new(proxy).visit(&headers(pairs), &extensions);
        visit.client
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
    fn a_network_contains_addresses_with_the_same_beginning() {
        let contains = |network: &str, address: &str| {
            let network = Network::parse(network).unwrap();
            network.contains(address.parse::<IpAddr>().unwrap().to_canonical())
        };
        for (network, inside, outside) in [
            ("172.16.0.0/12", "172.31.255.255", "172.32.0.0"),
            ("172.16.0.7/12", "172.16.0.1", "8.8.8.8"),
            ("10.0.0.1", "10.0.0.1", "10.0.0.2"),
            ("10.0.0.1/32", "::ffff:10.0.0.1", "10.0.0.0"),
            ("::ffff:10.0.0.0/104", "10.9.9.9", "11.0.0.0"),
            ("fd00::/8", "fdff::1", "fe80::1"),
            ("::1", "::1", "127.0.0.1"),
            ("0.0.0.0/0", "8.8.8.8", "2001:db8::1"),
        ] {
            assert!(contains(network, inside), "{network} {inside}");
            assert!(!contains(network, outside), "{network} {outside}");
        }
        for wrong in [
            "",
            "traefik",
            "10.0.0.0/33",
            "10.0.0.0/",
            "10.0.0.0/-1",
            "::/129",
        ] {
            assert!(Network::parse(wrong).is_none(), "{wrong}");
        }
    }

    fn visit(proxy: &Proxy, connection: &str, pairs: &[(&'static str, &'static str)]) -> Visit {
        let mut extensions = Extensions::new();
        extensions.insert(ConnectInfo(SocketAddr::new(connection.parse().unwrap(), 1)));
        Addresses::new(proxy).visit(&headers(pairs), &extensions)
    }

    #[test]
    fn links_begin_with_the_public_address() {
        let request = [
            ("host", "depaper"),
            ("x-forwarded-host", "Docs.example.com"),
            ("x-forwarded-port", "8443"),
            ("x-forwarded-proto", "https, http"),
        ];
        let origin = |proxy: &Proxy| visit(proxy, "10.0.0.1", &request).origin().unwrap();
        let mut proxy = proxy();
        assert_eq!(origin(&proxy), "http://depaper");
        proxy.https_header = Some(HttpsHeader {
            name: "HTTP_X_FORWARDED_PROTO".into(),
            value: "https".into(),
        });
        assert_eq!(origin(&proxy), "https://depaper");
        proxy.use_forwarded_host = true;
        assert_eq!(origin(&proxy), "https://docs.example.com");
        proxy.use_forwarded_port = true;
        assert_eq!(origin(&proxy), "https://docs.example.com:8443");
        // With a list, the headers count only from the proxies in it.
        proxy.trusted_proxies = vec!["10.0.0.0/30".into()];
        assert_eq!(origin(&proxy), "https://docs.example.com:8443");
        proxy.trusted_proxies = vec!["10.0.0.2".into()];
        assert_eq!(origin(&proxy), "http://depaper");

        proxy.trusted_proxies = Vec::new();
        let origin = |pairs: &[_]| visit(&proxy, "10.0.0.1", pairs).origin();
        // The client knows the port that it uses better than the last proxy.
        let port = [("host", "a:81"), ("x-forwarded-port", "8443")];
        assert_eq!(origin(&port).unwrap(), "http://a:81");
        for (port, expected) in [
            ("80", "http://a"),
            ("443", "http://a:443"),
            ("x", "http://a"),
        ] {
            let port = [("host", "a"), ("x-forwarded-port", port)];
            assert_eq!(origin(&port).unwrap(), expected);
        }
        let other = [("host", "a"), ("x-forwarded-proto", "http, https")];
        assert_eq!(origin(&other).unwrap(), "http://a");
        assert_eq!(origin(&[]), None);
        for wrong in [
            "",
            "a/b",
            "user@host",
            "a b",
            "a, b",
            ":80",
            "a:x",
            "a?b",
            "a#b",
        ] {
            assert_eq!(origin(&[("host", wrong)]), None, "{wrong}");
        }
    }

    #[test]
    fn the_server_answers_only_under_its_names() {
        let knows = |proxy: &Proxy, host: &'static str| {
            let visit = visit(proxy, "10.0.0.1", &[("host", host)]);
            Addresses::new(proxy).knows_host(&visit)
        };
        let mut proxy = proxy();
        assert!(knows(&proxy, "evil.test") && !knows(&proxy, ""));
        proxy.url = Some(Url::parse("https://Docs.example.com:444").unwrap());
        for good in [
            "docs.example.com",
            "DOCS.EXAMPLE.COM:8000",
            "docs.example.com.",
            "localhost:1",
            "127.0.0.1",
            "[::1]:8000",
        ] {
            assert!(knows(&proxy, good), "{good}");
        }
        for wrong in [
            "evil.test",
            "example.com",
            "a.docs.example.com",
            "127.0.0.2",
            "10.0.0.1",
        ] {
            assert!(!knows(&proxy, wrong), "{wrong}");
        }
        proxy.allowed_hosts = Some(vec![".Example.org".into(), "10.0.0.1".into()]);
        for good in [
            "example.org",
            "a.b.example.org",
            "10.0.0.1",
            "docs.example.com",
        ] {
            assert!(knows(&proxy, good), "{good}");
        }
        assert!(!knows(&proxy, "evilexample.org"));
        proxy.url = None;
        proxy.allowed_hosts = Some(Vec::new());
        assert!(knows(&proxy, "localhost") && !knows(&proxy, "example.org"));
        proxy.allowed_hosts = Some(vec!["*".into()]);
        assert!(knows(&proxy, "evil.test") && !Addresses::new(&proxy).names_host("evil.test"));
    }

    #[test]
    fn only_listed_origins_can_read_answers() {
        let mut proxy = proxy();
        let reads = |proxy: &Proxy, origin| {
            Addresses::new(proxy).is_reader(&HeaderValue::from_static(origin))
        };
        assert!(!reads(&proxy, "http://localhost:8000"));
        proxy.url = Some(Url::parse("https://docs.example.com").unwrap());
        proxy.cors_allowed_origins = vec!["https://app.example.net/".into(), "*".into()];
        assert!(reads(&proxy, "https://docs.example.com"));
        assert!(reads(&proxy, "https://app.example.net"));
        for wrong in [
            "null",
            "*",
            "http://app.example.net",
            "https://evil.test",
            "data:x",
        ] {
            assert!(!reads(&proxy, wrong), "{wrong}");
        }
    }

    #[test]
    fn only_known_origins_can_use_a_session() {
        let mut proxy = proxy();
        proxy.url = Some(Url::parse("https://docs.example.com").unwrap());
        proxy.csrf_trusted_origins =
            vec!["https://*.example.net".into(), "http://10.0.0.5:81".into()];
        let addresses = Addresses::new(&proxy);
        let own = visit(&proxy, "10.0.0.1", &[("host", "Depaper:8000")]);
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
