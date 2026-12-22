//! The small coloured mark before a file name, and the folder shapes, as the released app draws them.

use super::look::Look;
use iced::widget::{container, svg, text};
use iced::{Color, Element, Length};

const FOLDER: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="white" d="M1.5 3.5A1 1 0 0 1 2.5 2.5h3.2c.3 0 .6.1.8.3l.9.9h6.1a1 1 0 0 1 1 1v7.3a1 1 0 0 1-1 1H2.5a1 1 0 0 1-1-1z"/></svg>"#;
const FOLDER_OPEN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="white" d="M1.5 3.5A1 1 0 0 1 2.5 2.5h3.2c.3 0 .6.1.8.3l.9.9h5.1a1 1 0 0 1 1 1v1.3H4.2a1 1 0 0 0-.95.7L1.5 11.4zm3 3.5h10.3a.7.7 0 0 1 .67.9l-1.5 4.9a1 1 0 0 1-.96.7H2.5a1 1 0 0 1-.97-1.3l1.8-4.5a1 1 0 0 1 .93-.7z"/></svg>"#;

/// The width of the mark's column, so that names line up whatever the mark is.
pub const MARK_WIDTH: f32 = 18.0;

/// The kind of a file as the mark names it: its letters, and its colour on dark and on light themes.
pub fn file_kind(path: &str) -> (&'static str, u32, u32) {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let named = match name.as_str() {
        ".gitignore" | ".gitattributes" | ".gitmodules" => Some("git"),
        ".env" => Some("env"),
        ".editorconfig" | "dockerfile" | "makefile" => Some("config"),
        "package.json" => Some("json"),
        "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" => Some("lock"),
        "license" => Some("text"),
        _ if name.starts_with(".env") => Some("env"),
        _ => None,
    };
    let kind = named.unwrap_or_else(|| match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => by_extension(extension),
        _ => "file",
    });
    match kind {
        "ts" => ("TS", 0x4a9ae8, 0x1d5fa8),
        "tsx" => ("TS", 0x4fc1ff, 0x0b6fa3),
        "js" => ("JS", 0xe8c84a, 0x8a6d00),
        "jsx" => ("JS", 0x4fc1ff, 0x0b6fa3),
        "json" => ("{}", 0xcbcb41, 0x7a6b00),
        "md" => ("M↓", 0x6aa9d4, 0x2f6f9f),
        "css" => ("#", 0x42a5f5, 0x1565c0),
        "scss" => ("#", 0xe06c9f, 0xb0306e),
        "html" => ("<>", 0xe8754a, 0xb8431a),
        "py" => ("Py", 0x5aa9e6, 0x2b6cb0),
        "cs" => ("C#", 0xb58bf0, 0x6b3fa0),
        "shell" => ("sh", 0x8fcf8a, 0x2f7d32),
        "ps" => ("PS", 0x5fa4e8, 0x1f5fae),
        "yaml" => ("Y", 0xe0707a, 0xb0303c),
        "xml" => ("<>", 0xe2a45b, 0x9a5f12),
        "sql" => ("DB", 0xd9a441, 0x8a5a00),
        "image" => ("Im", 0xc39be0, 0x7a4aa8),
        "lock" => ("Lk", 0, 0),
        "git" => ("Gi", 0xe8754a, 0xb8431a),
        "env" => ("En", 0xa6c46a, 0x4f6b17),
        "text" => ("Tx", 0, 0),
        "config" => ("Cf", 0, 0),
        _ => ("≡", 0, 0),
    }
}

fn by_extension(extension: &str) -> &'static str {
    match extension {
        "ts" | "mts" | "cts" => "ts",
        "tsx" => "tsx",
        "js" | "mjs" | "cjs" => "js",
        "jsx" => "jsx",
        "json" | "jsonc" | "json5" => "json",
        "md" | "markdown" | "mdx" => "md",
        "css" | "less" => "css",
        "scss" | "sass" => "scss",
        "html" | "htm" | "vue" | "svelte" => "html",
        "py" => "py",
        "cs" | "csx" | "razor" | "cshtml" => "cs",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" | "psm1" | "psd1" => "ps",
        "yml" | "yaml" => "yaml",
        "xml" | "csproj" | "props" | "targets" | "xaml" => "xml",
        "sql" => "sql",
        "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "icns" => "image",
        "lock" => "lock",
        "env" => "env",
        "txt" | "log" => "text",
        "toml" | "ini" | "cfg" | "conf" | "sln" | "gradle" => "config",
        _ => "file",
    }
}

fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

fn dark(look: &Look) -> bool {
    let c = look.p.surface;
    c.r + c.g + c.b < 1.5
}

/// The mark of the file at `path`.
pub fn file_mark<'a, M: 'a>(look: &Look, path: &str) -> Element<'a, M> {
    let (glyph, on_dark, on_light) = file_kind(path);
    let color = if on_dark == 0 {
        look.p.text3
    } else if dark(look) {
        rgb(on_dark)
    } else {
        rgb(on_light)
    };
    container(
        text(glyph)
            .size(10.0)
            .font(super::fonts::mono())
            .color(color)
            .wrapping(text::Wrapping::None),
    )
    .center_x(Length::Fixed(MARK_WIDTH))
    .center_y(Length::Fixed(16.0))
    .into()
}

/// The folder shape, open or closed, in the mark's column.
pub fn folder_mark<'a, M: 'a>(look: &Look, open: bool) -> Element<'a, M> {
    let color = rgb(if dark(look) { 0xc09553 } else { 0x9a6b1a });
    let source = if open { FOLDER_OPEN } else { FOLDER };
    container(
        svg(svg::Handle::from_memory(source.as_bytes()))
            .width(14)
            .height(14)
            .style(move |_, _| svg::Style { color: Some(color) }),
    )
    .center_x(Length::Fixed(MARK_WIDTH))
    .into()
}
