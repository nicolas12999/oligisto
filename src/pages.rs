//! Las páginas propias: la de inicio y la de error. Las pinta el motor, como cualquier otra.

use crate::address::{HOME, SEARCH_URL};
use gosub_engine::events::{BlockReason, LoadError, TlsFailureKind};
use gosub_engine::internal_pages::{InternalPages, PageResponse};
use gosub_engine::places::{Places, PlacesHandle};
use std::fmt::Write as _;
use std::sync::Arc;

const STYLE: &str = "\
body { margin: 0; min-height: 100vh; background: #faf7f5; color: #2b2320; font-family: sans-serif; }
main { max-width: 640px; margin: 0 auto; padding: 72px 24px; }
h1 { margin: 0 0 8px; font-size: 40px; color: #b7410e; }
h2 { margin: 36px 0 8px; font-size: 16px; color: #7a6a62; }
p { line-height: 1.5; }
a { color: #b7410e; text-decoration: none; }
form { display: flex; margin: 28px 0 0; }
input[type=text] { flex: 1; padding: 10px 14px; font-size: 16px; border: 1px solid #d9cbc3; border-radius: 6px; background: #fff; }
button { margin-left: 8px; padding: 10px 18px; font-size: 16px; border: 0; border-radius: 6px; background: #b7410e; color: #fff; }
ul { margin: 0; padding: 0; list-style: none; }
li { padding: 7px 0; border-bottom: 1px solid #eee4de; }
.muted { color: #7a6a62; font-size: 13px; }
.detail { margin-top: 28px; padding: 12px; background: #f1e9e4; border-radius: 6px; font-family: monospace; font-size: 13px; }
";

pub fn register(pages: &InternalPages, places: PlacesHandle) {
    pages.register(
        HOME.trim_start_matches("gosub://"),
        Arc::new(move |_| Some(PageResponse::html(home(&*places)))),
    );
}

fn home(places: &dyn Places) -> String {
    let mut lists = String::new();
    let bookmarks = places.bookmarks();
    link_list(&mut lists, "Marcadores", bookmarks.iter().map(|b| (&*b.url, &*b.title)));
    let visited = places.query_visited("", 8);
    link_list(
        &mut lists,
        "Más visitados",
        visited.iter().map(|v| (&*v.url, &*v.title)),
    );

    document(
        "Inicio",
        &format!(
            "<h1>Óxido</h1>\
             <p class=\"muted\">Un navegador en Rust sobre el motor Gosub</p>\
             <form action=\"{SEARCH_URL}\" method=\"get\">\
             <input type=\"text\" name=\"q\" placeholder=\"Buscar en la web\">\
             <button type=\"submit\">Buscar</button></form>{lists}"
        ),
    )
}

fn link_list<'a>(out: &mut String, heading: &str, links: impl Iterator<Item = (&'a str, &'a str)>) {
    let mut items = String::new();
    for (url, title) in links {
        let title = if title.trim().is_empty() { url } else { title };
        let _ = write!(items, "<li><a href=\"{}\">{}</a></li>", escape(url), escape(title));
    }
    if !items.is_empty() {
        let _ = write!(out, "<h2>{heading}</h2><ul>{items}</ul>");
    }
}

/// La página que sustituye a una que no se ha podido cargar.
pub fn error(url: &str, error: &LoadError) -> String {
    let (title, explanation) = explain(error);
    let url = escape(url);
    document(
        title,
        &format!(
            "<h1>{title}</h1><p>{explanation}</p><p class=\"muted\">{url}</p>\
             <p><a href=\"{url}\">Volver a intentarlo</a></p>\
             <div class=\"detail\">{}</div>",
            escape(&error.to_string())
        ),
    )
}

fn explain(error: &LoadError) -> (&'static str, &'static str) {
    match error {
        LoadError::Connect { .. } => (
            "No se puede conectar",
            "El servidor no existe o no responde. Comprueba la dirección y tu conexión a internet.",
        ),
        LoadError::Timeout { .. } => ("El servidor tarda demasiado", "No ha respondido a tiempo."),
        LoadError::Tls { kind, .. } => (
            "La conexión no es segura",
            match kind {
                TlsFailureKind::Expired => "El certificado del sitio ha caducado.",
                TlsFailureKind::NotYetValid => "El certificado del sitio todavía no es válido.",
                TlsFailureKind::UnknownIssuer => "No se reconoce a quien ha emitido el certificado del sitio.",
                TlsFailureKind::HostnameMismatch => "El certificado es de otro sitio.",
                TlsFailureKind::Revoked => "El certificado del sitio ha sido revocado.",
                _ => "No se ha podido establecer una conexión cifrada con el sitio.",
            },
        ),
        LoadError::Blocked { reason } => (
            "Página bloqueada",
            match reason {
                BlockReason::BadPort => "Ese puerto está reservado para otros servicios.",
                BlockReason::UnsupportedScheme => "El navegador no conoce ese tipo de dirección.",
                _ => "Una política de seguridad impide cargarla.",
            },
        ),
        LoadError::InvalidUrl { .. } => ("La dirección no es válida", "Revisa que esté bien escrita."),
        LoadError::Redirect { .. } => (
            "Redirección incorrecta",
            "El sitio redirige a un lugar al que no se puede llegar.",
        ),
        LoadError::Transfer { .. } => ("Conexión interrumpida", "La conexión se ha cortado antes de terminar."),
        LoadError::Io { .. } => ("No se puede leer", "Ha fallado el acceso a un archivo local."),
        LoadError::Content { .. } => (
            "No se puede mostrar",
            "La respuesta no se ha podido interpretar como una página.",
        ),
        _ => ("No se puede cargar la página", "Ha ocurrido un error inesperado."),
    }
}

fn document(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"es\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>{STYLE}</style></head><body><main>{body}</main></body></html>"
    )
}

/// Los títulos y las direcciones vienen de la web: sin escapar, un sitio podría meter su propio
/// HTML en la página de inicio.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gosub_engine::places::MemoryPlaces;

    #[test]
    fn home_lists_places_and_escapes_them() {
        let places = MemoryPlaces::new();
        assert!(!home(&places).contains("Marcadores"));

        places.add_bookmark("https://a.test/?x=1&y=\"", "<script>malo</script>");
        places.record_visit("https://b.test/", "");
        let html = home(&places);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;malo"));
        assert!(html.contains("href=\"https://a.test/?x=1&amp;y=&quot;\""));
        // Sin título se enseña la dirección.
        assert!(html.contains(">https://b.test/</a>"));
    }

    #[test]
    fn errors_are_explained_and_escaped() {
        let cause = LoadError::Connect {
            message: "<b>dns</b>".into(),
        };
        let html = error("https://x.test/<i>", &cause);
        assert!(html.contains("No se puede conectar"));
        assert!(!html.contains("<b>") && !html.contains("<i>"));
    }
}
