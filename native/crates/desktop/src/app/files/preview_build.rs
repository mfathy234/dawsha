//! What a preview page is made of, read from the text and the project. Nothing here runs on the window thread.

use super::preview::{file_kind, FileKind};
use super::preview_diagram::{Diagram, DiagramKind};
use dawsha_chat::markdown::{parse, Block};
use dawsha_files::{PreviewState, IMAGE_PREVIEW_MAX_BYTES, PREVIEW_MAX_BYTES};
use iced::widget::{image, svg};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One tab's preview and the text it was made from.
#[derive(Debug, Default)]
pub struct Page {
    pub source: Arc<str>,
    pub colors: crate::diagram_draw::Colors,
    pub stale: bool,
    pub run: u64,
    pub content: Content,
    pub diagrams: Vec<Diagram>,
}

impl Page {
    /// Takes a new page, keeping the zoom of the diagrams that were there.
    pub fn take(&mut self, built: Built) {
        let before = std::mem::replace(&mut self.diagrams, built.diagrams);
        for (diagram, old) in self.diagrams.iter_mut().zip(before) {
            diagram.zoom = old.zoom;
            diagram.source_shown = old.source_shown;
            if diagram.source == old.source {
                diagram.drawn = old.drawn;
            }
        }
        self.content = built.content;
    }
}

#[derive(Debug, Clone, Default)]
pub enum Content {
    #[default]
    Loading,
    Markdown(Vec<Part>),
    /// An HTML page, shown by the web view.
    Html,
    /// The one diagram of a diagram file.
    Diagram,
    Svg(svg::Handle, usize),
    Image(image::Handle, usize),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum Part {
    Text(Arc<Vec<Block>>),
    Picture(image::Handle),
    Drawing(svg::Handle),
    /// A picture that is not shown, by its words.
    Missing(String),
}

#[derive(Debug, Clone)]
pub struct Built {
    pub content: Content,
    pub diagrams: Vec<Diagram>,
}

fn only(content: Content) -> Built {
    Built {
        content,
        diagrams: Vec::new(),
    }
}

/// The page of one file from its text.
pub fn build(root: &str, path: &str, text: &str) -> Built {
    let Some(kind) = file_kind(path) else {
        return only(Content::Failed("This file has no preview.".into()));
    };
    if kind == FileKind::Raster {
        return only(match dawsha_files::preview_file(root, path) {
            Ok(PreviewState::Image { data, .. }) => {
                let size = data.len();
                Content::Image(image::Handle::from_bytes(data), size)
            }
            Ok(PreviewState::TooLarge { message }) => Content::Failed(message),
            Ok(_) => Content::Failed("This image could not be shown.".into()),
            Err(error) => Content::Failed(error),
        });
    }
    if text.len() as u64 > PREVIEW_MAX_BYTES {
        return only(Content::Failed("File is too large to preview here.".into()));
    }
    match kind {
        FileKind::Markdown => markdown(root, path, text),
        FileKind::Html => only(Content::Html),
        FileKind::Svg => only(match safe_picture(text.as_bytes().to_vec()) {
            Some(handle) => Content::Svg(handle, text.len()),
            None => Content::Failed(
                "This image points at another file, so it is not shown here.".into(),
            ),
        }),
        FileKind::Mermaid => single(DiagramKind::Mermaid, text),
        FileKind::PlantUml | FileKind::Raster => single(DiagramKind::PlantUml, text),
    }
}

fn single(kind: DiagramKind, text: &str) -> Built {
    Built {
        content: Content::Diagram,
        diagrams: vec![Diagram::new(kind, text.into(), 1)],
    }
}

/// An SVG that loads no other file. A plain document type line is left out first.
fn safe_picture(mut bytes: Vec<u8>) -> Option<svg::Handle> {
    if let Some(from) = bytes.windows(9).position(|w| w == b"<!DOCTYPE") {
        let end = from + bytes[from..].iter().position(|byte| *byte == b'>')?;
        if bytes[from..end].contains(&b'[') {
            return None;
        }
        bytes.drain(from..=end);
    }
    crate::plantuml::safe_svg(&bytes).then(|| svg::Handle::from_memory(bytes))
}

/// The Markdown split at its picture lines, each text part read by the chat's Markdown.
fn markdown(root: &str, path: &str, text: &str) -> Built {
    let mut parts = Vec::new();
    let mut diagrams = Vec::new();
    let mut held = String::new();
    let mut fence: Option<bool> = None;
    for (number, line) in text.lines().enumerate() {
        let bare = line.trim_start_matches(['>', ' ']);
        if let Some(colon) = fence {
            let end = if colon { ":::" } else { "```" };
            if bare.trim_end() == end {
                fence = None;
                held.push_str(&line.replace(":::", "```"));
            } else {
                held.push_str(line);
            }
            held.push('\n');
            continue;
        }
        let colon = bare
            .strip_prefix(":::")
            .map(str::trim)
            .filter(|lang| diagram_kind(lang).is_some());
        if let Some(lang) = colon.or_else(|| bare.strip_prefix("```").map(str::trim)) {
            fence = Some(colon.is_some());
            if diagram_kind(lang).is_some() {
                diagrams.push(number + 2);
            }
            held.push_str(&line.replace(":::", "```"));
        } else if let Some(pictures) = picture_line(line) {
            push_text(&mut parts, &mut held);
            for (alt, url) in pictures {
                parts.push(picture(root, path, &alt, &url));
            }
            continue;
        } else {
            held.push_str(&without_pictures(line));
        }
        held.push('\n');
    }
    push_text(&mut parts, &mut held);
    let mut found = Vec::new();
    for part in &parts {
        if let Part::Text(blocks) = part {
            diagram_blocks(blocks, &mut found);
        }
    }
    let diagrams = found
        .into_iter()
        .zip(diagrams.into_iter().chain(std::iter::repeat(1)))
        .map(|((kind, source), line)| Diagram::new(kind, source.into(), line))
        .collect();
    Built {
        content: Content::Markdown(parts),
        diagrams,
    }
}

fn push_text(parts: &mut Vec<Part>, held: &mut String) {
    if !held.trim().is_empty() {
        parts.push(Part::Text(Arc::new(parse(held))));
    }
    held.clear();
}

pub fn diagram_kind(lang: &str) -> Option<DiagramKind> {
    match lang.to_ascii_lowercase().as_str() {
        "mermaid" => Some(DiagramKind::Mermaid),
        "plantuml" | "puml" => Some(DiagramKind::PlantUml),
        _ => None,
    }
}

fn diagram_blocks(blocks: &[Block], out: &mut Vec<(DiagramKind, String)>) {
    for block in blocks {
        match block {
            Block::Code { text, lang, .. } => {
                if let Some(kind) = diagram_kind(lang) {
                    out.push((kind, text.clone()));
                }
            }
            Block::Quote(inner) => diagram_blocks(inner, out),
            _ => {}
        }
    }
}

/// `![alt](url "title")` at the start of `rest`: its words, address and length.
fn picture_at(rest: &str) -> Option<(&str, &str, usize)> {
    let after = rest.strip_prefix("![")?;
    let mid = after.find("](")?;
    let close = mid + 2 + after[mid + 2..].find(')')?;
    let url = after[mid + 2..close].split_whitespace().next()?;
    Some((&after[..mid], url, close + 3))
}

/// The pictures of a line that holds nothing else.
fn picture_line(line: &str) -> Option<Vec<(String, String)>> {
    if line.starts_with("    ") {
        return None;
    }
    let mut rest = line.trim();
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (alt, url, length) = picture_at(rest)?;
        found.push((alt.to_string(), url.to_string()));
        rest = rest[length..].trim_start();
    }
    (!found.is_empty()).then_some(found)
}

/// A picture among words is its own words; inline code is left as written.
fn without_pictures(line: &str) -> String {
    let parts: Vec<String> = line
        .split('`')
        .enumerate()
        .map(|(at, part)| {
            if at % 2 == 1 {
                return part.to_string();
            }
            let mut out = String::new();
            let mut rest = part;
            while let Some(from) = rest.find("![") {
                out.push_str(&rest[..from]);
                match picture_at(&rest[from..]) {
                    Some((alt, _, length)) => {
                        out.push_str(if alt.is_empty() { "image" } else { alt });
                        rest = &rest[from + length..];
                    }
                    None => {
                        out.push_str("![");
                        rest = &rest[from + 2..];
                    }
                }
            }
            out.push_str(rest);
            out
        })
        .collect();
    parts.join("`")
}

fn picture(root: &str, from: &str, alt: &str, url: &str) -> Part {
    let words = if alt.is_empty() { "image" } else { alt };
    let missing = || Part::Missing(words.to_string());
    let Some(found) = resolve_inside(root, from, url) else {
        return missing();
    };
    if dawsha_files::PreviewKind::for_path(&found) != Some(dawsha_files::PreviewKind::Image) {
        return missing();
    }
    let file = Path::new(root).join(&found);
    if !std::fs::metadata(&file).is_ok_and(|meta| meta.len() <= IMAGE_PREVIEW_MAX_BYTES) {
        return missing();
    }
    let Ok(bytes) = std::fs::read(file) else {
        return missing();
    };
    if found.to_ascii_lowercase().ends_with(".svg") {
        safe_picture(bytes).map_or_else(missing, Part::Drawing)
    } else {
        Part::Picture(image::Handle::from_bytes(bytes))
    }
}

/// The project file a link or picture of `from` names; nothing for web addresses, other drives, shares or paths that
/// leave the project.
pub fn resolve_inside(root: &str, from: &str, url: &str) -> Option<String> {
    let url = decoded(url.split(['#', '?']).next()?)?.replace('\\', "/");
    if url.is_empty() || url.contains(':') || url.starts_with("//") {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if !url.starts_with('/') {
        parts = from.split('/').collect();
        parts.pop();
    }
    for part in url.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    let relative = parts.join("/");
    let local = |path: PathBuf| dawsha_core::local_path::is_local(&path).then_some(path);
    let root = local(std::fs::canonicalize(local(PathBuf::from(root))?).ok()?)?;
    let target = local(std::fs::canonicalize(root.join(&relative)).ok()?)?;
    (target.starts_with(&root) && target.is_file()).then_some(relative)
}

fn decoded(url: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(url.len());
    let mut rest = url.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let code = (*first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}
