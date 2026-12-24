//! Reads a chosen plan document. It is only read, never run, and its size is checked before its content is.

use std::fmt::Write;
use std::io::Read;
use std::path::Path;

use dawsha_missions::limits::{js_len, DOCUMENT_CHARS};
use dawsha_missions::planning::source_text;
use pdf_extract::{ConvertToFmt, Document, PlainTextOutput};

/// The most bytes a chosen document may have.
pub const MOST_BYTES: u64 = 10_000_000;
const TOO_LARGE: &str = "Choose a document under 10 MB.";
/// The most pages a PDF may have.
const MOST_PAGES: usize = 150;
const TOO_LONG: &str = "Split this PDF into smaller documents.";
const UNREAD_PDF: &str = "Could not read that PDF. Paste the document text instead.";

/// The text of a Markdown, text or PDF document, within the planner's limits. Runs off the window's thread.
pub fn read_document(path: &Path) -> Result<String, String> {
    let kind = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !matches!(kind.as_str(), "txt" | "md" | "markdown" | "pdf") {
        return Err("Choose Markdown, text or PDF.".into());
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
    if kind == "pdf" {
        return pdf_text(&bytes);
    }
    let text = String::from_utf8_lossy(&bytes);
    source_text(text.strip_prefix('\u{feff}').unwrap_or(&text))
}

/// The words of a PDF that has selectable text. The reader can panic on a broken file, which is an error here.
fn pdf_text(bytes: &[u8]) -> Result<String, String> {
    std::panic::catch_unwind(|| extract(bytes)).unwrap_or_else(|_| Err(UNREAD_PDF.into()))
}

fn extract(bytes: &[u8]) -> Result<String, String> {
    let mut document = Document::load_mem(bytes).map_err(|_| UNREAD_PDF.to_string())?;
    if document.is_encrypted() {
        document
            .decrypt("")
            .map_err(|_| "This PDF is protected. Paste the document text instead.".to_string())?;
    }
    if document.get_pages().len() > MOST_PAGES {
        return Err("Split the PDF into fewer than 151 pages.".into());
    }
    let mut text = Bounded::default();
    let read = pdf_extract::output_doc(&document, &mut PlainTextOutput::new(&mut text));
    if text.full {
        return Err(TOO_LONG.into());
    }
    read.map_err(|_| UNREAD_PDF.to_string())?;
    if text.words.trim().is_empty() {
        return Err("No selectable text found. Paste the document text instead.".into());
    }
    source_text(text.words.trim())
}

/// Text that stops growing at the planner's limit, so a small file cannot unpack into an endless one.
#[derive(Default)]
struct Bounded {
    words: String,
    length: usize,
    full: bool,
}

impl Write for Bounded {
    fn write_str(&mut self, part: &str) -> std::fmt::Result {
        self.length += js_len(part);
        if self.length > DOCUMENT_CHARS {
            self.full = true;
            return Err(std::fmt::Error);
        }
        self.words.push_str(part);
        Ok(())
    }
}

impl<'a> ConvertToFmt for &'a mut Bounded {
    type Writer = &'a mut Bounded;

    fn convert(self) -> Self::Writer {
        self
    }
}
