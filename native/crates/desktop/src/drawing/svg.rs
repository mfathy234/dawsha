//! The drawing as a picture: an SVG in the theme's colours, and its pixels.

use super::history::Items;
use super::model::{Ink, Item, Rect, Shape, WORDS_SIZE};
use super::stroke::{self, Seg};
use crate::theme::Palette;
use crate::ui::{fonts, look, Look};
use iced::Color;
use std::fmt::Write;

const MARGIN: f32 = 16.0;
const EMPTY: Rect = Rect {
    x0: 0.0,
    y0: 0.0,
    x1: 760.0,
    y1: 440.0,
};
const SIDE_MAX: f32 = 8192.0;
const PIXELS_MAX: f32 = 24_000_000.0;
/// The picture is drawn this much larger than the sheet, so it stays sharp.
const SHARP: f32 = 2.0;

/// The colours of a picture, taken from the theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub ground: Color,
    pub ink: Color,
    pub red: Color,
    pub blue: Color,
    pub amber: Color,
}

impl Colors {
    pub fn of(p: &Palette) -> Self {
        let look = Look::new(*p);
        Self {
            ground: p.surface,
            ink: p.text,
            red: p.err,
            blue: p.working,
            amber: look.ink(look::Ink::Needs),
        }
    }

    pub fn get(&self, ink: Ink) -> Color {
        match ink {
            Ink::Ink => self.ink,
            Ink::Red => self.red,
            Ink::Blue => self.blue,
            Ink::Amber => self.amber,
        }
    }
}

/// The box around everything drawn, or the empty sheet.
pub fn extent(items: &Items) -> Rect {
    items
        .iter()
        .map(|item| item.bounds())
        .reduce(Rect::joined)
        .unwrap_or(EMPTY)
}

/// `text` safe inside an SVG document.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn hex(color: Color) -> String {
    let [r, g, b, _] = color.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn path(item: &Item) -> String {
    let mut d = String::new();
    match &item.mark().shape {
        Shape::Stroke { p } => {
            let Some([x, y]) = p.first() else {
                return d;
            };
            let _ = write!(d, "M{x:.1} {y:.1}");
            if p.len() == 1 {
                d.push_str(" l0.01 0");
            }
            for seg in stroke::smooth(p) {
                let _ = match seg {
                    Seg::Quad { control: c, end: e } => {
                        write!(d, " Q{:.1} {:.1} {:.1} {:.1}", c[0], c[1], e[0], e[1])
                    }
                    Seg::Line { end: e } => write!(d, " L{:.1} {:.1}", e[0], e[1]),
                };
            }
        }
        Shape::Line { a, b } | Shape::Arrow { a, b } => {
            let _ = write!(d, "M{:.1} {:.1} L{:.1} {:.1}", a[0], a[1], b[0], b[1]);
            if matches!(item.mark().shape, Shape::Arrow { .. }) {
                for barb in stroke::barbs(*a, *b, item.mark().w.width()) {
                    let _ = write!(
                        d,
                        " M{:.1} {:.1} L{:.1} {:.1}",
                        b[0], b[1], barb[0], barb[1]
                    );
                }
            }
        }
        Shape::Box { .. } | Shape::Words { .. } => {}
    }
    d
}

fn element(out: &mut String, item: &Item, colors: &Colors) {
    let color = hex(colors.get(item.mark().c));
    let width = item.mark().w.width();
    let pen = format!(
        "stroke=\"{color}\" stroke-width=\"{width}\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\""
    );
    let _ = match &item.mark().shape {
        Shape::Box { .. } => {
            let r = item.bounds();
            write!(
                out,
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"4\" {pen}/>",
                r.x0,
                r.y0,
                r.width(),
                r.height()
            )
        }
        Shape::Words { at, s } => write!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"{}, {}\" font-size=\"{WORDS_SIZE}\" font-weight=\"500\" fill=\"{color}\">{}</text>",
            at[0],
            at[1],
            family(fonts::ui()),
            family(fonts::arabic()),
            escape(s)
        ),
        _ => write!(out, "<path d=\"{}\" {pen}/>", path(item)),
    };
}

fn family(font: iced::Font) -> String {
    match font.family {
        iced::font::Family::Name(name) => format!("'{}'", escape(name)),
        _ => "sans-serif".to_string(),
    }
}

pub fn document(items: &Items, colors: &Colors) -> String {
    let r = extent(items).grown(MARGIN);
    let (w, h) = (r.width().ceil(), r.height().ceil());
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{} {} {w} {h}\">",
        r.x0.floor(),
        r.y0.floor()
    );
    let _ = write!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" fill=\"{}\"/>",
        r.x0.floor(),
        r.y0.floor(),
        hex(colors.ground)
    );
    for item in items {
        element(&mut out, item, colors);
    }
    out.push_str("</svg>");
    out
}

/// The document's pixels, no larger than a picture may be.
pub fn raster(svg: &str) -> Result<resvg::tiny_skia::Pixmap, String> {
    use resvg::{tiny_skia, usvg};
    let failed = || "The drawing could not be made into a picture.".to_string();
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let database = options.fontdb_mut();
    database.load_system_fonts();
    for file in fonts::FILES {
        database.load_font_data(file.to_vec());
    }
    let tree = usvg::Tree::from_str(svg, &options).map_err(|_| failed())?;
    let size = tree.size();
    let scale = (SIDE_MAX / size.width())
        .min(SIDE_MAX / size.height())
        .min((PIXELS_MAX / (size.width() * size.height())).sqrt())
        .min(SHARP);
    let side = |length: f32| (length * scale).floor().max(1.0) as u32;
    let mut pixels =
        tiny_skia::Pixmap::new(side(size.width()), side(size.height())).ok_or_else(failed)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Ok(pixels)
}

pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    raster(svg)?
        .encode_png()
        .map_err(|error| format!("The picture could not be encoded: {error}"))
}
