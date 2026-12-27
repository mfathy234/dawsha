//! One diagram of a preview: drawing it with the chat's Mermaid or with PlantUML, copying it and saving it.

use super::preview::{PreviewMsg, Previews};
use crate::app::{App, Msg};
use crate::diagram_draw::{self, Colors, Format};
use crate::files_ui::FilesMsg;
use iced::widget::svg;
use iced::Task;
use std::path::Path;
use std::sync::Arc;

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
    let picture = diagram_draw::picture(svg);
    Drawn::Picture {
        handle: picture.handle,
        svg: picture.svg,
        width: picture.width,
        height: picture.height,
    }
}

pub fn draw(
    kind: DiagramKind,
    source: &str,
    colors: Colors,
    jar: &str,
    folder: &str,
    path: &str,
) -> Drawn {
    match kind {
        DiagramKind::Mermaid => match diagram_draw::paint(source, colors) {
            Ok(drawn) => picture(&drawn.svg),
            Err(fault) => Drawn::Failed {
                line: fault.line,
                error: fault.full(),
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
    let (kind, source, colors, run) = (diagram.kind, diagram.source.clone(), page.colors, page.run);
    let jar = app.settings.more.plantuml_jar_path.clone();
    let (file, key) = (path.to_string(), path.to_string());
    crate::work::perform(
        async move { draw(kind, &source, colors, &jar, &folder, &file) },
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
        DiagramKind::Mermaid => Colors::now(&app.settings).stage,
    };
    let svg: Arc<str> = match diagram.kind {
        DiagramKind::PlantUml => svg,
        DiagramKind::Mermaid => diagram_draw::with_ground(&svg, ground).into(),
    };
    let name = Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("diagram")
        .to_string();
    let key = path.to_string();
    crate::work::perform(
        diagram_draw::save(svg, name, Format::Either, ground),
        move |result| {
            Msg::Files(FilesMsg::Preview(PreviewMsg::Saved(
                key.clone(),
                index,
                result.map(|_| ()),
            )))
        },
    )
}
