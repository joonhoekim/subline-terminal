//! Whether a request may be answered at all, before who sent it is looked at: the name it
//! asked for, the page it came from, and how many tried to be let in and were not.

use std::{
    collections::VecDeque,
    net::IpAddr,
    time::{Duration, Instant},
};

use hyper::{
    HeaderMap,
    header::{COOKIE, HOST, HeaderName, ORIGIN},
};

/// The header that has the page's key. A page of another origin cannot send it without asking
/// first (CORS), which nothing here allows.
pub const KEY: HeaderName = HeaderName::from_static("x-subline-key");
const FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// An address the page is reached at beside the one listened on: `https://NAME` of what
/// carries the page to the network (`--origin`).
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    text: String,
}

impl Origin {
    /// `http://` or `https://` and a host with or without a port, nothing after it. Kept as a
    /// browser writes it: without the port its scheme has anyway.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_suffix('/').unwrap_or(text).to_ascii_lowercase();
        let (scheme, authority) = text.split_once("://").filter(|(scheme, _)| matches!(*scheme, "http" | "https"))?;
        let uri: hyper::http::uri::Authority = authority.parse().ok()?;
        let host = uri.host();
        let port = match authority.strip_prefix(host)? {
            "" => None,
            port => Some(port.strip_prefix(':').filter(|p| is_port(p))?.parse::<u16>().ok()?),
        };
        let port = port.filter(|p| *p != default_port(scheme)).map_or(String::new(), |p| format!(":{p}"));
        (!host.is_empty()).then(|| Self { text: format!("{scheme}://{host}{port}") })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether `host`, of a request, asks for this origin; what carries it here may name the
    /// port a browser leaves out.
    fn is_asked_for(&self, host: &str) -> bool {
        let Some((scheme, authority)) = self.text.split_once("://") else { return false };
        host == authority || host.strip_prefix(authority).and_then(|port| port.strip_prefix(':')) == Some(&default_port(scheme).to_string())
    }

    pub fn secure(&self) -> bool {
        self.text.starts_with("https://")
    }
}

fn default_port(scheme: &str) -> u16 {
    if scheme == "https" { 443 } else { 80 }
}

fn header<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    let mut all = headers.get_all(name).iter();
    let one = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(one)
}

/// The host of `host[:port]`, an IPv6 address without its brackets.
fn host_of(authority: &str) -> Option<&str> {
    match authority.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once(']')?;
            (port.is_empty() || port.strip_prefix(':').is_some_and(is_port)).then_some(host)
        }
        None => match authority.split_once(':') {
            Some((host, port)) => is_port(port).then_some(host),
            None => Some(authority),
        },
    }
}

fn is_port(port: &str) -> bool {
    port.parse::<u16>().is_ok() && port.bytes().all(|b| b.is_ascii_digit())
}

/// The origins a request on a connection to `local` may come from; none when the host it
/// asked for is not this server's. A name that an attacker's DNS points here (rebinding) is not
/// one: the host has to be the very address connected to, `localhost` for this machine's own,
/// or one of the origins `given`. The port may be any, as a tunnel's other end has its own.
fn origins(headers: &HeaderMap, local: IpAddr, given: &[Origin]) -> Option<Vec<String>> {
    let host = header(headers, &HOST)?.to_ascii_lowercase();
    let named = host_of(&host)?;
    let here = match named.parse::<IpAddr>() {
        Ok(ip) => ip.to_canonical() == local.to_canonical() || (ip.is_loopback() && local.to_canonical().is_loopback()),
        Err(_) => named == "localhost" && local.to_canonical().is_loopback(),
    };
    let of_given = given.iter().any(|o| o.is_asked_for(&host));
    if !here && !of_given {
        return None;
    }
    // What carries a given origin here may ask by this address.
    let mut all: Vec<String> = given.iter().map(|o| o.text.clone()).collect();
    if here {
        all.push(format!("http://{host}"));
    }
    Some(all)
}

/// Whether the host asked for is this server's.
pub fn host_is_ours(headers: &HeaderMap, local: IpAddr, given: &[Origin]) -> bool {
    origins(headers, local, given).is_some()
}

/// Whether the request came from this server's own page. One that `writes` has to say so
/// (`Origin`, which every browser sends with a POST); one that reads must not say otherwise.
pub fn from_our_page(headers: &HeaderMap, local: IpAddr, given: &[Origin], writes: bool) -> bool {
    let Some(ours) = origins(headers, local, given) else { return false };
    if headers.contains_key(FETCH_SITE) && header(headers, &FETCH_SITE) != Some("same-origin") {
        return false;
    }
    if !headers.contains_key(ORIGIN) {
        return !writes;
    }
    header(headers, &ORIGIN).is_some_and(|from| ours.iter().any(|o| o == from))
}

/// Whether the page the request came from was carried over TLS, so that its cookie is kept to it.
pub fn over_tls(headers: &HeaderMap) -> bool {
    header(headers, &ORIGIN).is_some_and(|o| o.starts_with("https://"))
}

/// The value of cookie `name`.
pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let all = headers.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    all.filter_map(|pair| pair.trim().split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| v)
}

pub fn key(headers: &HeaderMap) -> Option<&str> {
    header(headers, &KEY)
}

/// The tokens tried that no link had. They are counted together, whoever tried: behind a tunnel
/// or a proxy every request comes from this machine. Devices already let in are not held up.
#[derive(Default)]
pub struct Failures {
    at: VecDeque<Instant>,
}

pub const MOST_FAILURES: usize = 10;
pub const FAILURES_WITHIN: Duration = Duration::from_secs(10 * 60);

impl Failures {
    /// How long until a token may be tried again; none when one may now.
    pub fn wait(&mut self, now: Instant) -> Option<Duration> {
        while self.at.front().is_some_and(|&t| now.duration_since(t) >= FAILURES_WITHIN) {
            self.at.pop_front();
        }
        (self.at.len() >= MOST_FAILURES).then(|| FAILURES_WITHIN - now.duration_since(self.at[0]))
    }

    pub fn failed(&mut self, now: Instant) {
        self.at.push_back(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn headers(all: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in all {
            map.append(HeaderName::from_bytes(name.as_bytes()).unwrap(), value.parse().unwrap());
        }
        map
    }

    #[test]
    fn a_host_that_is_not_ours_is_refused() {
        let vpn: IpAddr = "100.64.0.7".parse().unwrap();
        let given = [Origin::parse("https://box.example.ts.net").unwrap()];
        let ours = |host, local| host_is_ours(&headers(&[("host", host)]), local, &given);
        for host in ["127.0.0.1:7780", "localhost:9000", "LOCALHOST", "[::1]:7780", "box.example.ts.net"] {
            assert!(ours(host, LOOPBACK), "{host}");
        }
        for host in [
            "evil.example",
            "evil.example:7780",
            "localhost.evil.example",
            "127.0.0.1.evil.example",
            "box.example.ts.net:1",
            "100.64.0.7",
            "",
            "[::1",
            "127.0.0.1:x",
            "127.0.0.1:+80",
        ] {
            assert!(!ours(host, LOOPBACK), "{host}");
        }
        assert!(ours("100.64.0.7:7780", vpn) && !ours("100.64.0.8:7780", vpn));
        assert!(!ours("localhost:7780", vpn), "a name of this machine is not the other's");
        assert!(ours("127.0.0.1:7780", "::ffff:127.0.0.1".parse().unwrap()), "one socket for both kinds of address");
        assert!(!host_is_ours(&headers(&[]), LOOPBACK, &given));
        assert!(!host_is_ours(&headers(&[("host", "localhost"), ("host", "evil.example")]), LOOPBACK, &given));
    }

    #[test]
    fn a_request_from_another_page_is_refused() {
        let given = [Origin::parse("https://box.example.ts.net").unwrap()];
        let from = |all: &[(&str, &str)], writes| from_our_page(&headers(all), LOOPBACK, &given, writes);
        let host = ("host", "localhost:7780");
        assert!(from(&[host, ("origin", "http://localhost:7780"), ("sec-fetch-site", "same-origin")], true));
        assert!(from(&[host], false) && !from(&[host], true), "what writes says where it is from");
        for origin in ["http://localhost:3000", "https://localhost:7780", "http://evil.example", "null", "http://127.0.0.1:7780"] {
            assert!(!from(&[host, ("origin", origin)], true) && !from(&[host, ("origin", origin)], false), "{origin}");
        }
        for site in ["cross-site", "same-site", "none"] {
            assert!(!from(&[host, ("sec-fetch-site", site)], false), "{site}");
        }
        assert!(from(&[("host", "box.example.ts.net"), ("origin", "https://box.example.ts.net")], true));
        assert!(from(&[("host", "127.0.0.1:7780"), ("origin", "https://box.example.ts.net")], true), "a proxy that asks by the address");
        assert!(!from(&[("host", "box.example.ts.net"), ("origin", "http://box.example.ts.net")], true));
    }

    #[test]
    fn an_origin_is_a_scheme_and_a_host() {
        assert_eq!(Origin::parse("https://Box.example/").unwrap().as_str(), "https://box.example");
        assert!(Origin::parse("https://box.example:8443").unwrap().secure());
        for text in ["box.example", "https://", "https://a/b", "ftp://a", "https://a@b", "https://a b", "https://a:", "https://a:x", "https://a:99999"] {
            assert_eq!(Origin::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_port_a_scheme_has_anyway_is_left_out_as_browsers_do() {
        let as_kept = |text| Origin::parse(text).unwrap().as_str().to_owned();
        for (given, kept) in [
            ("https://box.example:443", "https://box.example"),
            ("http://box.example:80/", "http://box.example"),
            ("https://box.example:80", "https://box.example:80"),
            ("http://box.example:443", "http://box.example:443"),
            ("https://[fd00::1]:443", "https://[fd00::1]"),
        ] {
            assert_eq!(as_kept(given), kept);
        }
        let given = [Origin::parse("https://box.example:443").unwrap()];
        let ours = |host| from_our_page(&headers(&[("host", host), ("origin", "https://box.example")]), LOOPBACK, &given, true);
        assert!(ours("box.example") && ours("box.example:443"), "a proxy may name the port");
        assert!(!ours("box.example:80") && !ours("box.example:4430") && !ours("box.example.evil:443"));
    }

    #[test]
    fn a_cookie_is_found_by_its_whole_name() {
        let h = headers(&[("cookie", "a=1; subline_x=no; subline_xy=yes"), ("cookie", "b=2")]);
        assert_eq!((cookie(&h, "subline_xy"), cookie(&h, "b"), cookie(&h, "c")), (Some("yes"), Some("2"), None));
    }

    #[test]
    fn after_many_failures_none_is_tried_for_a_while() {
        let (mut failures, start) = (Failures::default(), Instant::now());
        for i in 0..MOST_FAILURES as u32 {
            assert_eq!(failures.wait(start + Duration::from_secs(1) * i), None);
            failures.failed(start + Duration::from_secs(1) * i);
        }
        assert_eq!(failures.wait(start + Duration::from_secs(60)), Some(FAILURES_WITHIN - Duration::from_secs(60)));
        assert_eq!(failures.wait(start + FAILURES_WITHIN), None, "the first is forgotten");
    }
}
