//! Our own pages: home and error. The engine renders them like any other.

use crate::address::HOME;
use crate::app::shorten;
use crate::text;
use gosub_engine::events::{BlockReason, LoadError, TlsFailureKind};
use gosub_engine::internal_pages::{InternalPages, PageResponse};
use gosub_engine::places::{Places, PlacesHandle};
use parking_lot::Mutex;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use url::Url;

const LIGHT: &str = ":root { --page: #fffdfc; --text: #2b2320; --weak: #7d6e67; --surface: #f6eeea; --line: #eadfd9; --accent: #b7410e; }";
const PRIVATE: &str = ":root { --page: #1a1523; --text: #ebe5f3; --weak: #a195b2; --surface: #271f36; --line: #3b3050; --accent: #b896f5; }";
const DARK: &str = ":root { --page: #1e1917; --text: #eee6e2; --weak: #a89a93; --surface: #2b2421; --line: #3d322e; --accent: #e5804e; }";

const STYLE: &str = "\
body { margin: 0; min-height: 100vh; background: var(--page); color: var(--text); font-family: Inter, sans-serif; }
main { max-width: 560px; margin: 0 auto; padding: 21vh 24px 48px; }
h1 { margin: 0 0 12px; font-size: 26px; font-weight: 600; }
h2 { margin: 36px 0 10px; font-size: 12px; font-weight: 500; color: var(--weak); }
p { margin: 0 0 12px; line-height: 1.5; }
a { color: var(--accent); text-decoration: none; }
form { margin: 24px 0 0; }
input { box-sizing: border-box; width: 100%; padding: 14px 18px; font-family: inherit; font-size: 16px; color: var(--text); background: var(--surface); border: 1px solid var(--line); border-radius: 14px; }
input:focus { outline: none; border-color: var(--accent); }
.brand { text-align: center; font-size: 34px; }
.about { margin: 28px 0 0; color: var(--weak); font-size: 14px; text-align: center; }
.links { display: flex; flex-wrap: wrap; gap: 8px; }
.links a { padding: 8px 13px; font-size: 13px; color: var(--text); background: var(--surface); border-radius: 10px; }
.weak { color: var(--weak); font-size: 13px; }
.detail { margin-top: 28px; padding: 14px 16px; background: var(--surface); border-radius: 12px; color: var(--weak); font-family: monospace; font-size: 12px; line-height: 1.5; }
";

/// What the pages need to know about the browser, which can change while it is open.
pub struct Look {
    pub dark: AtomicBool,
    pub private: bool,
    /// The search engine, as [`Settings::search_template`](crate::settings::Settings::search_template)
    /// gives it.
    pub search: Mutex<String>,
}

impl Look {
    fn colors(&self) -> &'static str {
        if self.private {
            PRIVATE
        } else if self.dark.load(Ordering::Relaxed) {
            DARK
        } else {
            LIGHT
        }
    }
}

pub fn register(pages: &InternalPages, places: PlacesHandle, look: Arc<Look>) {
    pages.register(
        HOME.trim_start_matches("gosub://"),
        Arc::new(move |_| Some(PageResponse::html(home(&*places, &look)))),
    );
}

fn home(places: &dyn Places, look: &Look) -> String {
    let mut below = String::new();
    if look.private {
        for paragraph in [text::private_forgets(), text::private_limits()] {
            let _ = write!(below, "<p class=\"about\">{paragraph}</p>");
        }
    } else {
        let bookmarks = places.bookmarks();
        link_list(
            &mut below,
            text::bookmarks(),
            bookmarks.iter().map(|b| (&*b.url, &*b.title)),
        );
        let mut visited = places.query_visited("", 12);
        visited.retain(|v| !bookmarks.iter().any(|b| b.url == v.url));
        visited.truncate(8);
        let links = visited.iter().map(|v| (&*v.url, &*v.title));
        link_list(&mut below, text::most_visited(), links);
    }
    let brand = if look.private {
        text::private_mode()
    } else {
        crate::NAME
    };
    let form = search_form(&look.search.lock());
    document(
        text::home_title(),
        &format!("<h1 class=\"brand\">{brand}</h1>{form}{below}"),
        look,
    )
}

/// A form that searches like the address bar does. A form cannot send its text anywhere but in a
/// parameter, so the URL of the engine is taken apart: the parameter with `%s` is the text field.
fn search_form(template: &str) -> String {
    let Ok(mut action) = Url::parse(template) else {
        return String::new();
    };
    let mut fields = String::new();
    for (name, value) in action.query_pairs() {
        let name = escape(&name);
        let _ = if value == "%s" {
            write!(
                fields,
                "<input type=\"text\" name=\"{name}\" placeholder=\"{}\" autofocus>",
                escape(text::search_web())
            )
        } else {
            write!(
                fields,
                "<input type=\"hidden\" name=\"{name}\" value=\"{}\">",
                escape(&value)
            )
        };
    }
    action.set_query(None);
    let action = escape(action.as_str());
    format!("<form action=\"{action}\" method=\"get\">{fields}</form>")
}

fn link_list<'a>(out: &mut String, heading: &str, links: impl Iterator<Item = (&'a str, &'a str)>) {
    let mut items = String::new();
    for (url, title) in links {
        let title = if title.trim().is_empty() { url } else { title };
        let title = escape(&shorten(title, 32));
        let _ = write!(items, "<a href=\"{}\">{title}</a>", escape(url));
    }
    if !items.is_empty() {
        let _ = write!(out, "<h2>{heading}</h2><div class=\"links\">{items}</div>");
    }
}

/// The page that stands in for one that could not be loaded.
pub fn error(url: &str, error: &LoadError, look: &Look) -> String {
    let (title, explanation) = explain(error);
    let url = escape(url);
    document(
        title,
        &format!(
            "<h1>{title}</h1><p>{explanation}</p><p class=\"weak\">{url}</p>\
             <p><a href=\"{url}\">{}</a></p>\
             <div class=\"detail\">{}</div>",
            text::try_again(),
            escape(&error.to_string())
        ),
        look,
    )
}

fn explain(error: &LoadError) -> (&'static str, &'static str) {
    match error {
        LoadError::Connect { .. } => (text::connect_error(), text::connect_error_why()),
        LoadError::Timeout { .. } => (text::timeout_error(), text::timeout_error_why()),
        LoadError::Tls { kind, .. } => (
            text::tls_error(),
            match kind {
                TlsFailureKind::Expired => text::tls_expired(),
                TlsFailureKind::NotYetValid => text::tls_not_yet_valid(),
                TlsFailureKind::UnknownIssuer => text::tls_unknown_issuer(),
                TlsFailureKind::HostnameMismatch => text::tls_wrong_host(),
                TlsFailureKind::Revoked => text::tls_revoked(),
                _ => text::tls_other(),
            },
        ),
        LoadError::Blocked { reason } => (
            text::blocked_error(),
            match reason {
                BlockReason::BadPort => text::blocked_port(),
                BlockReason::UnsupportedScheme => text::blocked_scheme(),
                _ => text::blocked_policy(),
            },
        ),
        LoadError::InvalidUrl { .. } => (text::url_error(), text::url_error_why()),
        LoadError::Redirect { .. } => (text::redirect_error(), text::redirect_error_why()),
        LoadError::Transfer { .. } => (text::transfer_error(), text::transfer_error_why()),
        LoadError::Io { .. } => (text::file_error(), text::file_error_why()),
        LoadError::Content { .. } => (text::content_error(), text::content_error_why()),
        _ => (text::other_error(), text::other_error_why()),
    }
}

fn document(title: &str, body: &str, look: &Look) -> String {
    let colors = look.colors();
    format!(
        "<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>{colors}{STYLE}</style></head><body><main>{body}</main></body></html>",
        text::html_language()
    )
}

/// Titles and addresses come from the web: unescaped, a site could put HTML of its own in the home
/// page.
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

    fn look(private: bool) -> Look {
        Look {
            dark: AtomicBool::new(false),
            private,
            search: Mutex::new("https://find.test/go?lang=es&q=%s".into()),
        }
    }

    #[test]
    fn home_lists_places_and_escapes_them() {
        let places = MemoryPlaces::new();
        assert!(!home(&places, &look(false)).contains("Marcadores"));

        places.add_bookmark("https://a.test/?x=1&y=\"", "<script>malo</script>");
        places.record_visit("https://b.test/", "");
        // It is in the bookmarks already.
        places.record_visit("https://a.test/?x=1&y=\"", "Repetida");
        let html = home(&places, &look(false));
        assert!(!html.contains("<script>"));
        assert!(!html.contains("Repetida"));
        assert!(html.contains("&lt;script&gt;malo"));
        assert!(html.contains("href=\"https://a.test/?x=1&amp;y=&quot;\""));
        // Without a title, the address is shown.
        assert!(html.contains(">https://b.test/</a>"));
    }

    #[test]
    fn a_private_home_lists_nothing() {
        let places = MemoryPlaces::new();
        places.add_bookmark("https://a.test/", "A");
        places.record_visit("https://b.test/", "B");
        let html = home(&places, &look(true));
        assert!(html.contains("Modo incógnito"));
        assert!(!html.contains("a.test") && !html.contains("b.test"));
    }

    #[test]
    fn the_form_searches_with_the_chosen_engine() {
        let form = search_form("https://find.test/go?lang=\"es&q=%s");
        assert!(form.contains("action=\"https://find.test/go\""), "{form}");
        assert!(
            form.contains("type=\"hidden\" name=\"lang\" value=\"&quot;es\""),
            "{form}"
        );
        assert!(form.contains("type=\"text\" name=\"q\""), "{form}");
    }

    #[test]
    fn errors_are_explained_and_escaped() {
        let cause = LoadError::Connect {
            message: "<b>dns</b>".into(),
        };
        let html = error("https://x.test/<i>", &cause, &look(false));
        assert!(html.contains("No se puede conectar"));
        assert!(!html.contains("<b>") && !html.contains("<i>"));
    }
}
