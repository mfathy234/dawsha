//! Safe, bounded previews for project files and diagrams.

mod markdown;
pub use markdown::{markdown_blocks, MarkdownBlock, MarkdownSpan, MarkdownStyle};
use std::fs;
use std::path::{Component, Path};

/// The largest HTML or text preview accepted by Electron.
pub const PREVIEW_MAX_BYTES: u64 = 1024 * 1024;
/// The largest image shown by Electron.
pub const IMAGE_PREVIEW_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// A file extension with a dedicated Electron preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    /// Rendered Markdown document.
    Markdown,
    /// Inert HTML source.
    Html,
    /// Raster or SVG image.
    Image,
    /// PlantUML source.
    PlantUml,
    /// Mermaid source.
    Mermaid,
}

impl PreviewKind {
    /// Finds the preview kind from a path's final extension, without regard to case.
    pub fn for_path(path: &str) -> Option<Self> {
        let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "md" | "markdown" => Some(Self::Markdown),
            "html" | "htm" => Some(Self::Html),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => Some(Self::Image),
            "puml" | "plantuml" | "pu" | "iuml" => Some(Self::PlantUml),
            "mmd" => Some(Self::Mermaid),
            _ => None,
        }
    }
}

/// The safe content returned for a project file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewState {
    /// Structured Markdown rendered by the native view.
    Markdown { blocks: Vec<MarkdownBlock> },
    /// HTML is displayed as source and never executed.
    Source { text: String },
    /// Bounded image bytes for a native raster or SVG widget.
    Image { mime: String, data: Vec<u8> },
    /// Rendered Mermaid SVG.
    DiagramSvg { kind: PreviewKind, svg: Vec<u8> },
    /// Diagram source when its syntax is unsupported or invalid.
    DiagramSource { kind: PreviewKind, text: String },
    /// Refusal due to Electron's preview size limit.
    TooLarge { message: String },
}

/// Reads and classifies one project-relative preview path after resolving symlinks inside the root.
pub fn preview_file(root: &str, relative: &str) -> Result<PreviewState, String> {
    let root =
        fs::canonicalize(root).map_err(|_| "Could not open the project folder.".to_string())?;
    let relative_path = Path::new(relative);
    if relative_path.is_absolute()
        || relative_path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("The preview path must stay inside the project folder.".to_string());
    }
    let target = fs::canonicalize(root.join(relative_path))
        .map_err(|_| "Could not open the preview file.".to_string())?;
    if !target.starts_with(&root) {
        return Err("The preview path must stay inside the project folder.".to_string());
    }
    let metadata =
        fs::metadata(&target).map_err(|_| "Could not inspect the preview file.".to_string())?;
    if !metadata.is_file() {
        return Err("That is a folder, not a file.".to_string());
    }
    let kind = PreviewKind::for_path(relative);
    let limit = if kind == Some(PreviewKind::Image) {
        IMAGE_PREVIEW_MAX_BYTES
    } else {
        PREVIEW_MAX_BYTES
    };
    if metadata.len() > limit {
        return Ok(PreviewState::TooLarge {
            message: if kind == Some(PreviewKind::Image) {
                "This image is larger than 8 MB, so it is not shown here.".to_string()
            } else {
                "File is too large to preview here.".to_string()
            },
        });
    }
    let bytes = fs::read(target).map_err(|_| "Could not read the preview file.".to_string())?;
    match kind {
        Some(PreviewKind::Markdown) => {
            let text = String::from_utf8(bytes)
                .map_err(|_| "This file isn't UTF-8, so it is not shown here.".to_string())?;
            Ok(PreviewState::Markdown {
                blocks: markdown::markdown_blocks(&text),
            })
        }
        Some(PreviewKind::Html) => Ok(PreviewState::Source {
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }),
        Some(PreviewKind::Image) => Ok(PreviewState::Image {
            mime: image_mime(relative).to_string(),
            data: bytes,
        }),
        Some(PreviewKind::Mermaid) => {
            let text = String::from_utf8(bytes)
                .map_err(|_| "This file isn't UTF-8, so it is not shown here.".to_string())?;
            match mermaid_svg::render(&text) {
                Ok(svg) => Ok(PreviewState::DiagramSvg {
                    kind: PreviewKind::Mermaid,
                    svg: svg.into_bytes(),
                }),
                Err(_) => Ok(PreviewState::DiagramSource {
                    kind: PreviewKind::Mermaid,
                    text,
                }),
            }
        }
        Some(kind @ PreviewKind::PlantUml) => Ok(PreviewState::DiagramSource {
            kind,
            text: String::from_utf8(bytes)
                .map_err(|_| "This file isn't UTF-8, so it is not shown here.".to_string())?,
        }),
        None => Ok(PreviewState::Source {
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }),
    }
}

fn image_mime(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .map_or("", |value| value)
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/svg+xml",
    }
}
