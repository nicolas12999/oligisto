//! The address bar: decides whether what was typed is an address or a search.

use std::net::{Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// The home page, served by [`crate::pages`].
pub const HOME: &str = "gosub://home";

/// Schemes that are opened as they are. A closed list, because `localhost:8080` also parses as a
/// valid URL (with the scheme `localhost`).
const SCHEMES: [&str; 9] = [
    "http", "https", "file", "data", "gosub", "about", "gemini", "gopher", "finger",
];

/// The URL that what the user typed leads to, or `None` if nothing was typed. `engine` is the search
/// engine, as [`Settings::search_template`](crate::settings::Settings::search_template) gives it.
pub fn resolve(input: &str, engine: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    // `? text` forces a search, for what looks like a domain and is not (`node.js`).
    if let Some(query) = input.strip_prefix('?') {
        return Some(search(query.trim(), engine));
    }
    if let Ok(url) = Url::parse(input) {
        if SCHEMES.contains(&url.scheme()) {
            return Some(url.into());
        }
    }
    as_host(input).or_else(|| Some(search(input, engine)))
}

/// The address as it is shown in the bar: empty on the home page.
pub fn display(url: &str) -> &str {
    if url == HOME || url == "about:blank" {
        ""
    } else {
        url
    }
}

/// Just the site, where the whole address does not fit: `es.wikipedia.org`.
pub fn site(url: &str) -> String {
    match Url::parse(url).ok().as_ref().and_then(Url::host_str) {
        Some(host) => host.strip_prefix("www.").unwrap_or(host).to_string(),
        None => url.to_string(),
    }
}

/// Where a link in the page `base` leads, or `None` if the page may not open it: a website does not
/// get to local files or internal pages, not even in a new tab.
pub fn link_target(base: &str, href: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    let target = base.join(href).ok()?;
    let allowed = matches!(target.scheme(), "http" | "https")
        || (target.scheme() == base.scheme() && matches!(base.scheme(), "file" | "gemini" | "gopher" | "finger"));
    allowed.then(|| target.into())
}

/// The connection to the site is not encrypted. This computer does not count: nothing leaves it.
pub fn is_insecure(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else { return false };
    url.scheme() == "http"
        && !match url.host() {
            Some(Host::Domain(host)) => host == "localhost" || host.ends_with(".localhost"),
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        }
}

fn search(query: &str, engine: &str) -> String {
    let query: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    engine.replacen("%s", &query, 1)
}

/// `example.com/path`, `localhost:3000`, `192.168.1.1`... with the scheme that suits it.
fn as_host(input: &str) -> Option<String> {
    if input.contains(char::is_whitespace) {
        return None;
    }
    let authority = input.split(['/', '?', '#']).next()?;
    // `someone@example.com` is an email address, not a host with a user name.
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, has_port) = split_port(authority);

    let local = host.eq_ignore_ascii_case("localhost")
        || host.parse::<Ipv4Addr>().is_ok()
        || host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .is_some_and(|h| h.parse::<Ipv6Addr>().is_ok());
    // Only the port tells a name on the local network (`server:8080`) from a word.
    let scheme = if local || (has_port && !host.contains('.')) {
        "http"
    } else if looks_like_domain(host) {
        "https"
    } else {
        return None;
    };
    Url::parse(&format!("{scheme}://{input}")).ok().map(String::from)
}

fn split_port(authority: &str) -> (&str, bool) {
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && port.parse::<u16>().is_ok() => (host, true),
        _ => (authority, false),
    }
}

/// Labels that are not empty and a top-level domain made of letters: rules out `3.14` and
/// `hello...`.
fn looks_like_domain(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    let Some((rest, tld)) = host.rsplit_once('.') else {
        return false;
    };
    let tld_ok = tld.chars().count() >= 2 && (tld.chars().all(char::is_alphabetic) || tld.starts_with("xn--"));
    tld_ok
        && rest
            .split('.')
            .all(|label| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINE: &str = "https://find.test/?q=%s&lang=es";

    fn to(input: &str) -> String {
        resolve(input, ENGINE).unwrap()
    }

    #[test]
    fn nothing_goes_nowhere() {
        assert_eq!(resolve("   ", ENGINE), None);
    }

    #[test]
    fn full_urls_are_kept() {
        assert_eq!(to("http://example.com/a?b#c"), "http://example.com/a?b#c");
        assert_eq!(to(" gosub://home "), "gosub://home");
        assert_eq!(to("file:///etc/hostname"), "file:///etc/hostname");
    }

    #[test]
    fn domains_get_https() {
        assert_eq!(to("gosub.io"), "https://gosub.io/");
        assert_eq!(
            to("es.wikipedia.org/wiki/Óxido"),
            "https://es.wikipedia.org/wiki/%C3%93xido"
        );
        assert_eq!(to("example.com:8443"), "https://example.com:8443/");
        assert_eq!(to("españa.es"), "https://xn--espaa-rta.es/");
    }

    #[test]
    fn local_servers_get_http() {
        assert_eq!(to("localhost:3000/x"), "http://localhost:3000/x");
        assert_eq!(to("192.168.1.1"), "http://192.168.1.1/");
        assert_eq!(to("[::1]:8080"), "http://[::1]:8080/");
        assert_eq!(to("nas:5000"), "http://nas:5000/");
    }

    #[test]
    fn the_rest_is_a_search() {
        for query in [
            "rust",
            "qué es rust",
            "3.14",
            "yo@example.com",
            "hola...",
            "c++ vs rust",
            "javascript:alert(1)",
        ] {
            assert!(to(query).starts_with("https://find.test/"), "{query} -> {}", to(query));
        }
        assert_eq!(to("a&b c"), "https://find.test/?q=a%26b+c&lang=es");
    }

    #[test]
    fn question_mark_forces_a_search() {
        assert_eq!(to("? node.js"), "https://find.test/?q=node.js&lang=es");
    }

    #[test]
    fn sites_are_named_by_host() {
        assert_eq!(site("https://www.a.test/x?y"), "a.test");
        assert_eq!(site("http://127.0.0.1:8080/"), "127.0.0.1");
        assert_eq!(site("file:///tmp/a.html"), "file:///tmp/a.html");
    }

    #[test]
    fn links_are_resolved_and_kept_in_their_world() {
        let link = |href| link_target("https://a.test/dir/x.html", href);
        assert_eq!(link("y.html").as_deref(), Some("https://a.test/dir/y.html"));
        assert_eq!(link("//b.test/").as_deref(), Some("https://b.test/"));
        for href in [
            "file:///etc/passwd",
            "gosub://config",
            "javascript:alert(1)",
            "data:text/html,x",
        ] {
            assert_eq!(link(href), None, "{href}");
        }
        assert_eq!(link_target("file:///a/b", "c").as_deref(), Some("file:///a/c"));
        assert_eq!(link_target(HOME, "https://a.test/").as_deref(), Some("https://a.test/"));
    }

    #[test]
    fn only_remote_http_is_insecure() {
        assert!(is_insecure("http://example.com/"));
        assert!(is_insecure("http://192.168.1.1/"));
        for url in [
            "https://example.com/",
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://[::1]/",
            HOME,
        ] {
            assert!(!is_insecure(url), "{url}");
        }
    }

    #[test]
    fn home_is_shown_empty() {
        assert_eq!(display(HOME), "");
        assert_eq!(display("https://gosub.io/"), "https://gosub.io/");
    }
}
