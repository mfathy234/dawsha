//! What a preview of untrusted HTML may load, and the headers it is served with.

use std::sync::Arc;

/// The made-up origin a preview is served from; nothing is listening there and nothing leaves the machine.
const ORIGIN: &str = "http://dawsha-preview.localhost/";
/// The address of the previewed page. Relative addresses in it resolve beside it.
pub(crate) const DOCUMENT: &str = "http://dawsha-preview.localhost/?dawsha-page";

/// Reads a file beside the page by its path below the page's folder: its content type and bytes.
pub type AssetReader = Arc<dyn Fn(&str) -> Option<(&'static str, Vec<u8>)> + Send + Sync>;

/// An untrusted page to show.
#[derive(Clone)]
pub struct PreviewPage {
    /// Its text.
    pub html: Arc<str>,
    /// How its own folder is read; `None` for a page that may load no file.
    pub files: Option<AssetReader>,
}

/// What one request of a preview is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load {
    /// The page itself.
    Document,
    /// A file below the page's folder.
    Asset(String),
    /// Anything else; it is answered with a refusal.
    Blocked,
}

/// Decides one request. Only the preview's own origin is ever answered.
pub fn load_of(url: &str) -> Load {
    let url = url.split('#').next().unwrap_or_default();
    if url == DOCUMENT {
        return Load::Document;
    }
    let Some(rest) = url.strip_prefix(ORIGIN) else {
        return Load::Blocked;
    };
    let path = rest.split('?').next().unwrap_or_default();
    let mut parts = Vec::new();
    for part in path.split('/').filter(|part| !part.is_empty()) {
        match decoded(part) {
            Some(name) if name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0']) => {
                parts.push(name)
            }
            _ => return Load::Blocked,
        }
    }
    if parts.is_empty() {
        return Load::Blocked;
    }
    Load::Asset(parts.join("/"))
}

fn decoded(part: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(part.len());
    let mut rest = part.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        if *first == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
}

/// Whether a request may be answered at all: the preview's own, and data carried inside the page.
pub(crate) fn may_load(url: &str) -> bool {
    url.starts_with("data:") || url == "about:blank" || load_of(url) != Load::Blocked
}

/// Whether the view may navigate there: only to the page, also to a place inside it.
pub(crate) fn stays(url: &str) -> bool {
    url == "about:blank" || load_of(url) == Load::Document
}

/// Whether a clicked link is one to offer to the system browser.
pub(crate) fn leaves_for_web(url: &str) -> bool {
    !url.starts_with(ORIGIN) && crate::is_web_url(url)
}

/// The content security policy of every answer: the second lock behind the request filter.
pub(crate) fn policy(beside: bool) -> String {
    let own = if beside { ORIGIN } else { "" };
    format!(
        "sandbox allow-popups; default-src 'none'; script-src 'none'; style-src 'unsafe-inline' {own}; \
         img-src data: {own}; font-src data: {own}; media-src data: {own}; connect-src 'none'; \
         base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'"
    )
}
