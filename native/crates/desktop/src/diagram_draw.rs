//! Drawing Mermaid in the app's colours, and turning a drawing into saved files and pixels. Shared by notes, the chat
//! thread and the file preview. Diagram text is data: nothing in it is run, and a drawing that would load is refused.

use crate::theme::Palette;
use crate::ui::look::mix;
use iced::widget::svg;
use iced::Color;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// A diagram longer than this is not drawn.
pub const SOURCE_MAX: usize = crate::chat_view_state::DIAGRAM_MAX;
const PNG_SIDE_MAX: f32 = 8192.0;
/// Pictures are made at twice their size, so they stay sharp on dense screens.
const PNG_SCALE: f32 = 2.0;
const PNG_PIXELS_MAX: f32 = 24_000_000.0;
const FONT: &str = "Geist, 'Dawsha Arabic', sans-serif";

/// The colours a drawing is made with; a picture is kept by them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Colors {
    pub stage: [u8; 3],
    text: [u8; 3],
    muted: [u8; 3],
    boxes: [u8; 3],
    line: [u8; 3],
    note: [u8; 3],
}

fn bytes(color: Color) -> [u8; 3] {
    let [r, g, b, _] = color.into_rgba8();
    [r, g, b]
}

impl Colors {
    pub fn of(p: &Palette) -> Self {
        Self {
            stage: bytes(p.well),
            text: bytes(p.text),
            muted: bytes(p.text2),
            boxes: bytes(mix(p.text, p.well, 12.0)),
            line: bytes(mix(p.text, p.well, 55.0)),
            note: bytes(mix(p.needs, p.well, 18.0)),
        }
    }

    pub fn now(settings: &crate::settings::Settings) -> Self {
        Self::of(&crate::theme::palette_of(settings))
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn theme(colors: Colors) -> mermaid_svg::Theme {
    let mut theme = mermaid_svg::Theme::default_theme();
    let [stage, text, muted, boxes, line, note] = [
        colors.stage,
        colors.text,
        colors.muted,
        colors.boxes,
        colors.line,
        colors.note,
    ]
    .map(hex);
    theme.fg = text.into();
    theme.fg_muted = muted.into();
    theme.bg = stage.clone().into();
    for fill in [
        &mut theme.actor_fill,
        &mut theme.activation_fill,
        &mut theme.frame_label_fill,
        &mut theme.flow_node_fill,
        &mut theme.flow_node_stroke,
        &mut theme.flow_cluster_fill,
    ] {
        *fill = boxes.clone().into();
    }
    for stroke in [
        &mut theme.lifeline,
        &mut theme.actor_stroke,
        &mut theme.arrow_stroke,
        &mut theme.activation_stroke,
        &mut theme.flow_edge_stroke,
        &mut theme.flow_cluster_stroke,
    ] {
        *stroke = line.clone().into();
    }
    theme.note_fill = note.clone().into();
    theme.note_stroke = note.into();
    theme.flow_label_bg = stage.into();
    theme.font_family = FONT.into();
    theme.responsive = false;
    theme
}

/// A drawn diagram with the size its view box gives.
#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: svg::Handle,
    pub svg: Arc<str>,
    pub width: f32,
    pub height: f32,
}

/// Why a diagram could not be drawn, and the line that is wrong when the drawing names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub line: Option<usize>,
    pub reason: String,
}

impl Fault {
    fn plain(reason: &str) -> Self {
        Self {
            line: None,
            reason: reason.to_string(),
        }
    }

    /// As one sentence that names the line.
    pub fn full(&self) -> String {
        match self.line {
            Some(line) => format!("parse error at line {line}: {}", self.reason),
            None => self.reason.clone(),
        }
    }
}

fn view_box(svg: &str) -> [f32; 4] {
    let view: Vec<f32> = svg
        .split_once("viewBox=\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .map(|view| view.split_whitespace().filter_map(|n| n.parse().ok()))
        .map(Iterator::collect)
        .unwrap_or_default();
    match view.as_slice() {
        [x, y, width, height] if *width > 0.0 && *height > 0.0 => [*x, *y, *width, *height],
        _ => [0.0, 0.0, 640.0, 480.0],
    }
}

/// People are drawn in lines, but the boxes beside them have no edge.
fn plain_boxes(svg: &str, colors: Colors) -> String {
    let fill = hex(colors.boxes);
    svg.replace(
        &format!(
            "fill=\"{fill}\" stroke=\"{}\" stroke-width=\"1.5\" rx=\"4\"",
            hex(colors.line)
        ),
        &format!("fill=\"{fill}\" stroke=\"none\" rx=\"8\""),
    )
}

/// How drawings are read: with the app's own fonts, and never loading anything.
fn reading() -> resvg::usvg::Options<'static> {
    use resvg::usvg::{fontdb::Database, Options};
    static FONTS: OnceLock<Arc<Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        for file in crate::ui::fonts::FILES {
            fonts.load_font_data(file.to_vec());
        }
        Arc::new(fonts)
    });
    let mut options = Options {
        fontdb: fonts.clone(),
        ..Options::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
}

/// The drawing with its words as shapes: the window's own reader knows only the fonts Windows has.
fn shaped(svg: &str) -> Option<String> {
    let tree = resvg::usvg::Tree::from_str(svg, &reading()).ok()?;
    Some(tree.to_string(&resvg::usvg::WriteOptions::default()))
}

pub fn picture(svg: &str) -> Picture {
    let [_, _, width, height] = view_box(svg);
    Picture {
        handle: svg::Handle::from_memory(
            shaped(svg).unwrap_or_else(|| svg.to_string()).into_bytes(),
        ),
        svg: svg.into(),
        width,
        height,
    }
}

fn fault(error: mermaid_svg::RenderError) -> Fault {
    let first = |text: String| text.lines().next().unwrap_or_default().to_string();
    match error {
        mermaid_svg::RenderError::Parse(mermaid_svg::ParseError::Syntax {
            line, message, ..
        }) => Fault {
            line: Some(line),
            reason: first(message),
        },
        other => Fault::plain(&first(other.to_string())),
    }
}

/// Draws one Mermaid source. A drawing that would load anything is refused.
pub fn paint(source: &str, colors: Colors) -> Result<Picture, Fault> {
    if source.len() > SOURCE_MAX {
        return Err(Fault::plain("This diagram is too long to draw."));
    }
    let drawn = std::panic::catch_unwind(|| mermaid_svg::render_with(source, &theme(colors)))
        .map_err(|_| Fault::plain("This diagram could not be drawn."))?
        .map_err(fault)?;
    if drawn.contains("<image") || drawn.contains("<script") {
        return Err(Fault::plain("The diagram asks to load another file."));
    }
    let root = drawn.split('>').next().unwrap_or_default();
    let drawn = match root.contains("font-weight") {
        true => drawn,
        false => drawn.replacen("<svg ", "<svg font-weight=\"500\" ", 1),
    };
    Ok(picture(&plain_boxes(&drawn, colors)))
}

/// The drawing with its ground under it, for a file that stands on its own.
pub fn with_ground(svg: &str, ground: [u8; 3]) -> String {
    let body = svg
        .find("<svg")
        .and_then(|at| svg[at..].find('>').map(|end| at + end + 1));
    let [x, y, width, height] = view_box(svg);
    match body {
        Some(at) => format!(
            "{}<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" fill=\"{}\"/>{}",
            &svg[..at],
            hex(ground),
            &svg[at..]
        ),
        None => svg.to_string(),
    }
}

/// The diagram as pixels on its ground colour, held to the released size limits.
pub fn raster(source: &str, ground: [u8; 3]) -> Option<resvg::tiny_skia::Pixmap> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(source, &reading()).ok()?;
    let size = tree.size();
    let scale = (PNG_SIDE_MAX / size.width())
        .min(PNG_SIDE_MAX / size.height())
        .min((PNG_PIXELS_MAX / (size.width() * size.height())).sqrt())
        .min(PNG_SCALE);
    let side = |length: f32| (length * scale).round().max(1.0) as u32;
    let mut pixels = tiny_skia::Pixmap::new(side(size.width()), side(size.height()))?;
    pixels.fill(tiny_skia::Color::from_rgba8(
        ground[0], ground[1], ground[2], 255,
    ));
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Some(pixels)
}

/// `source` drawn at exactly `width` by `height` on nothing, to lay over a picture of that size.
pub fn layer(source: &str, width: u32, height: u32) -> Option<resvg::tiny_skia::Pixmap> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(source, &reading()).ok()?;
    let size = tree.size();
    let mut pixels = tiny_skia::Pixmap::new(width, height)?;
    let scale = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, scale, &mut pixels.as_mut());
    Some(pixels)
}

pub fn png(source: &str, ground: [u8; 3]) -> Option<Vec<u8>> {
    raster(source, ground)?.encode_png().ok()
}

/// The kinds of file a save offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Svg,
    Png,
    Either,
}

impl Format {
    fn filters(self) -> &'static [(&'static str, &'static str)] {
        const SVG: (&str, &str) = ("SVG image", "svg");
        const PNG: (&str, &str) = ("PNG image", "png");
        match self {
            Self::Svg => &[SVG],
            Self::Png => &[PNG],
            Self::Either => &[SVG, PNG],
        }
    }
}

/// Asks where to save and writes the file. The name of the file written, or None when the person cancelled.
pub async fn save(
    svg: Arc<str>,
    stem: String,
    format: Format,
    ground: [u8; 3],
) -> Result<Option<String>, String> {
    let first = format.filters()[0].1;
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title("Save picture as…")
        .set_file_name(format!("{stem}.{first}"));
    for (name, extension) in format.filters() {
        dialog = dialog.add_filter(*name, &[*extension]);
    }
    let Some(file) = dialog.save_file().await else {
        return Ok(None);
    };
    if !dawsha_core::local_path::is_local(file.path()) {
        return Err("Network and device paths are not used.".to_string());
    }
    let as_png = Path::new(file.path())
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let bytes = if as_png {
        png(&svg, ground).ok_or("This picture could not be converted to PNG.")?
    } else {
        svg.as_bytes().to_vec()
    };
    file.write(&bytes)
        .await
        .map_err(|_| "Could not save this picture.".to_string())?;
    Ok(Some(file.file_name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_line_is_named() {
        let broken = "sequenceDiagram\n    A->>B: hi\n    Shop--Till 9 stamps";
        let fault = paint(broken, Colors::default()).unwrap_err();
        assert_eq!(fault.line, Some(3));
        assert!(paint("sequenceDiagram\n    A->>B: hi", Colors::default()).is_ok());
    }

    #[test]
    fn a_drawing_is_shown_in_the_apps_font_and_its_boxes_have_no_edge() {
        let colors = Colors {
            boxes: [1, 2, 3],
            line: [4, 5, 6],
            ..Colors::default()
        };
        let source = "sequenceDiagram\n    actor A\n    participant B\n    A->>B: hi";
        let drawn = paint(source, colors).unwrap();
        assert!(drawn.svg.contains("stroke=\"none\" rx=\"8\""));
        assert!(drawn.svg.contains("stroke=\"#040506\""));
        let shown = shaped(&drawn.svg).unwrap();
        assert!(!shown.contains("<text") && shown.contains("<path"));
    }
}
