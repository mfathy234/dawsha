//! Reads a chosen plan document. It is only read, never run, and its size is checked before its content is.

use std::io::Read;
use std::path::Path;

use dawsha_missions::planning::source_text;

/// The most bytes a chosen document may have.
pub const MOST_BYTES: u64 = 10_000_000;
const TOO_LARGE: &str = "Choose a document under 10 MB.";

/// The text of a Markdown or text document, within the planner's limits. Runs off the window's thread.
pub fn read_document(path: &Path) -> Result<String, String> {
    let kind = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if kind == "pdf" {
        return Err("PDF files cannot be read yet. Paste the document text instead.".into());
    }
    if !matches!(kind.as_str(), "txt" | "md" | "markdown") {
        return Err("Choose a Markdown or text file.".into());
    }
    let unread = |_| "Could not read that document.".to_string();
    let meta = std::fs::metadata(path).map_err(unread)?;
    if !meta.is_file() {
        return Err("Choose a document file.".into());
    }
    if meta.len() > MOST_BYTES {
        return Err(TOO_LARGE.into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unread)?
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MOST_BYTES {
        return Err(TOO_LARGE.into());
    }
    let text = String::from_utf8_lossy(&bytes);
    source_text(text.strip_prefix('\u{feff}').unwrap_or(&text))
}
