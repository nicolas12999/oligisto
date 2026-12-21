//! La barra de direcciones: decide si lo escrito es una dirección o una búsqueda.

use std::net::{Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// La versión ligera de DuckDuckGo, que funciona sin JavaScript. La otra que hay sin él
/// (`html.duckduckgo.com`) el motor la deja en blanco.
pub const SEARCH_URL: &str = "https://lite.duckduckgo.com/lite/";

/// La página de inicio, que sirve [`crate::pages`].
pub const HOME: &str = "gosub://home";

/// Esquemas que se abren tal cual. Una lista cerrada, porque `localhost:8080` también se
/// analiza como una URL válida (de esquema `localhost`).
const SCHEMES: [&str; 9] = [
    "http", "https", "file", "data", "gosub", "about", "gemini", "gopher", "finger",
];

/// La URL a la que lleva lo que el usuario ha escrito, o `None` si no ha escrito nada.
pub fn resolve(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    // `? texto` fuerza una búsqueda, para lo que parece un dominio sin serlo (`node.js`).
    if let Some(query) = input.strip_prefix('?') {
        return Some(search(query.trim()));
    }
    if let Ok(url) = Url::parse(input) {
        if SCHEMES.contains(&url.scheme()) {
            return Some(url.into());
        }
    }
    as_host(input).or_else(|| Some(search(input)))
}

/// La dirección tal como se enseña en la barra: vacía en la página de inicio.
pub fn display(url: &str) -> &str {
    if url == HOME || url == "about:blank" {
        ""
    } else {
        url
    }
}

/// A dónde lleva un enlace de la página `base`, o `None` si la página no puede abrirlo: una web no
/// llega a los archivos locales ni a las páginas internas, tampoco en una pestaña nueva.
pub fn link_target(base: &str, href: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    let target = base.join(href).ok()?;
    let allowed = matches!(target.scheme(), "http" | "https")
        || (target.scheme() == base.scheme() && matches!(base.scheme(), "file" | "gemini" | "gopher" | "finger"));
    allowed.then(|| target.into())
}

/// La conexión con el sitio no va cifrada. El propio equipo no cuenta: no sale a la red.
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

pub fn search(query: &str) -> String {
    let query: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    format!("{SEARCH_URL}?q={query}")
}

/// `ejemplo.com/ruta`, `localhost:3000`, `192.168.1.1`... con el esquema que le corresponde.
fn as_host(input: &str) -> Option<String> {
    if input.contains(char::is_whitespace) {
        return None;
    }
    let authority = input.split(['/', '?', '#']).next()?;
    // `alguien@ejemplo.com` es un correo, no una dirección con usuario.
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
    // Un nombre de la red local (`servidor:8080`) solo se distingue de una palabra por el puerto.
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

/// Etiquetas no vacías y un dominio de primer nivel de letras: descarta `3.14` y `hola...`.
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

    fn to(input: &str) -> String {
        resolve(input).unwrap()
    }

    #[test]
    fn nothing_goes_nowhere() {
        assert_eq!(resolve("   "), None);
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
            assert!(to(query).starts_with(SEARCH_URL), "{query} -> {}", to(query));
        }
        assert_eq!(to("a&b c"), format!("{SEARCH_URL}?q=a%26b+c"));
    }

    #[test]
    fn question_mark_forces_a_search() {
        assert_eq!(to("? node.js"), format!("{SEARCH_URL}?q=node.js"));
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
