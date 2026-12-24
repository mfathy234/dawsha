//! One diagram of a preview: drawing it with the chat's Mermaid or with PlantUML, copying it and saving it.

use super::preview::{PreviewMsg, Previews};
use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use iced::widget::svg;
use iced::Task;
use std::path::Path;
use std::sync::Arc;

const PNG_SIDE_MAX: f32 = 8192.0;
const PNG_PIXELS_MAX: f32 = 24_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramKind {
    Mermaid,
    PlantUml,
}

#[derive(Debug, Clone)]
pub enum Drawn {
    Drawing,
    Picture {
        handle: svg::Handle,
        svg: Arc<str>,
        width: f32,
        height: f32,
    },
    NoJava,
    NoJar {
        custom: bool,
        why: Option<String>,
    },
    Failed {
        error: String,
        line: Option<usize>,
    },
}

#[derive(Debug, Clone)]
pub struct Diagram {
    pub kind: DiagramKind,
    pub source: Arc<str>,
    /// The file's line of the first source line.
    pub line: usize,
    pub drawn: Drawn,
    pub zoom: f32,
    pub source_shown: bool,
    pub downloading: bool,
    pub notice: Option<String>,
}

impl Diagram {
    pub fn new(kind: DiagramKind, source: Arc<str>, line: usize) -> Self {
        Self {
            kind,
            source,
            line,
            drawn: Drawn::Drawing,
            zoom: 1.0,
            source_shown: false,
            downloading: false,
            notice: None,
        }
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.25, 8.0);
    }
}

/// A picture with the size its view box gives.
pub fn picture(svg: &str) -> Drawn {
    let view: Vec<f32> = svg
        .split_once("viewBox=\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .map(|view| view.split_whitespace().filter_map(|n| n.parse().ok()))
        .map(Iterator::collect)
        .unwrap_or_default();
    let (width, height) = match view.as_slice() {
        [_, _, width, height] if *width > 0.0 && *height > 0.0 => (*width, *height),
        _ => (640.0, 480.0),
    };
    Drawn::Picture {
        handle: svg::Handle::from_memory(svg.as_bytes().to_vec()),
        svg: svg.into(),
        width,
        height,
    }
}

/// The line a Mermaid error names.
fn named_line(error: &str) -> Option<usize> {
    let lower = error.to_ascii_lowercase();
    let rest = &lower[lower.find("line ")? + 5..];
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

pub fn draw(
    kind: DiagramKind,
    source: &str,
    dark: bool,
    jar: &str,
    folder: &str,
    path: &str,
) -> Drawn {
    match kind {
        DiagramKind::Mermaid => match crate::app::chat_view::paint(source, dark) {
            Ok((svg, _)) => picture(&svg),
            Err(error) => Drawn::Failed {
                line: named_line(&error),
                error: error.replacen("parse error: parse error", "parse error", 1),
            },
        },
        DiagramKind::PlantUml => match crate::plantuml::draw(jar, folder, path, source) {
            crate::plantuml::Outcome::Drawn(bytes) => picture(&String::from_utf8_lossy(&bytes)),
            crate::plantuml::Outcome::NoJava => Drawn::NoJava,
            crate::plantuml::Outcome::NoJar { custom, why } => Drawn::NoJar { custom, why },
            crate::plantuml::Outcome::Failed { error, line } => Drawn::Failed { error, line },
        },
    }
}

pub(super) fn redraw(app: &App, path: &str, index: usize) -> Task<Msg> {
    let Some(page) = app.files.previews.pages.get(path) else {
        return Task::none();
    };
    let (Some(diagram), Some(folder)) = (page.diagrams.get(index), app.files.folder.clone()) else {
        return Task::none();
    };
    let (kind, source, dark, run) = (diagram.kind, diagram.source.clone(), page.dark, page.run);
    let jar = app.settings.more.plantuml_jar_path.clone();
    let (file, key) = (path.to_string(), path.to_string());
    crate::work::perform(
        async move { draw(kind, &source, dark, &jar, &folder, &file) },
        move |drawn| {
            Msg::Files(FilesMsg::Preview(PreviewMsg::Drawn(
                key.clone(),
                run,
                index,
                drawn,
            )))
        },
    )
}

/// The drawing that copy and save act on: the pressed diagram, else the first.
fn chosen<'a>(previews: &'a Previews, path: &str) -> Option<(usize, &'a Diagram, Arc<str>)> {
    let diagrams = &previews.pages.get(path)?.diagrams;
    let index = if previews.selected < diagrams.len() {
        previews.selected
    } else {
        0
    };
    let diagram = diagrams.get(index)?;
    match &diagram.drawn {
        Drawn::Picture { svg, .. } => Some((index, diagram, svg.clone())),
        _ => None,
    }
}

pub(super) fn copy(app: &mut App, path: &str) -> Task<Msg> {
    let Some((index, _, svg)) = chosen(&app.files.previews, path) else {
        app.files.notice = Some("Open a diagram to copy it as SVG.".to_string());
        return Task::none();
    };
    if let Some(page) = app.files.previews.pages.get_mut(path) {
        if let Some(diagram) = page.diagrams.get_mut(index) {
            diagram.notice = Some("Diagram copied as SVG.".to_string());
        }
    }
    iced::clipboard::write(svg.to_string())
}

pub(super) fn save(app: &mut App, path: &str) -> Task<Msg> {
    let Some((index, diagram, svg)) = chosen(&app.files.previews, path) else {
        app.files.notice = Some("Open a diagram to save it.".to_string());
        return Task::none();
    };
    let ground = match diagram.kind {
        DiagramKind::PlantUml => [255, 255, 255],
        DiagramKind::Mermaid => {
            let color = crate::theme::palette_of(&app.settings).surface;
            let [r, g, b, _] = color.into_rgba8();
            [r, g, b]
        }
    };
    let name = Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("diagram")
        .to_string();
    let key = path.to_string();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Save diagram as…")
                .set_file_name(format!("{name}.svg"))
                .add_filter("SVG image", &["svg"])
                .add_filter("PNG image", &["png"])
                .save_file()
                .await
            else {
                return Ok(());
            };
            if !dawsha_core::local_path::is_local(file.path()) {
                return Err("Network and device paths are not used.".to_string());
            }
            let as_png = file
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            let bytes = if as_png {
                png(&svg, ground)
                    .ok_or_else(|| "This diagram could not be converted to PNG.".to_string())?
            } else {
                svg.as_bytes().to_vec()
            };
            file.write(&bytes)
                .await
                .map_err(|_| "Could not save this diagram.".to_string())
        },
        move |result| {
            Msg::Files(FilesMsg::Preview(PreviewMsg::Saved(
                key.clone(),
                index,
                result,
            )))
        },
    )
}

/// The diagram as PNG on its ground colour, held to the released size limits.
pub fn png(source: &str, ground: [u8; 3]) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let fonts = options.fontdb_mut();
    fonts.load_system_fonts();
    for file in crate::ui::fonts::FILES {
        fonts.load_font_data(file.to_vec());
    }
    let tree = usvg::Tree::from_str(source, &options).ok()?;
    let size = tree.size();
    let shrink = (PNG_SIDE_MAX / size.width())
        .min(PNG_SIDE_MAX / size.height())
        .min((PNG_PIXELS_MAX / (size.width() * size.height())).sqrt())
        .min(1.0);
    let side = |length: f32| (length * shrink).round().max(1.0) as u32;
    let mut pixels = tiny_skia::Pixmap::new(side(size.width()), side(size.height()))?;
    pixels.fill(tiny_skia::Color::from_rgba8(
        ground[0], ground[1], ground[2], 255,
    ));
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(shrink, shrink),
        &mut pixels.as_mut(),
    );
    pixels.encode_png().ok()
}
