//! The Preview side of a Files tab: which tabs show it, and the pages built away from the window thread and kept until
//! the text changes.

use super::preview_build::Built;
use super::preview_diagram as diagram;
use crate::app::{App, Layout, Msg};
use crate::files_ui::{FilesMode, FilesMsg, FilesState, TabBody};
use iced::keyboard::{self, Key};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{mouse, Point, Task};
use std::collections::HashMap;
use std::sync::Arc;

pub use super::preview_build::{build, diagram_kind, resolve_inside, Content, Page, Part};
pub use super::preview_diagram::{draw as draw_diagram, Diagram, DiagramKind, Drawn};

/// What the open tabs preview.
#[derive(Debug, Default)]
pub struct Previews {
    /// The tabs whose Preview / Source choice was made; the others follow their file type.
    pub choice: HashMap<String, bool>,
    pub pages: HashMap<String, Page>,
    /// The diagram that copy and save act on.
    pub selected: usize,
    /// Whether the PlantUML download is being asked about.
    pub ask_download: bool,
    /// The pointer's last place while a diagram is dragged.
    drag: Option<Point>,
    run: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Markdown,
    PlantUml,
    Mermaid,
    Svg,
    Raster,
}

/// The files that have a preview. HTML has none: the web view here cannot be shut off from scripts and the network.
pub fn file_kind(path: &str) -> Option<FileKind> {
    use dawsha_files::PreviewKind;
    Some(match PreviewKind::for_path(path)? {
        PreviewKind::Markdown => FileKind::Markdown,
        PreviewKind::PlantUml => FileKind::PlantUml,
        PreviewKind::Mermaid => FileKind::Mermaid,
        PreviewKind::Image if path.to_ascii_lowercase().ends_with(".svg") => FileKind::Svg,
        PreviewKind::Image => FileKind::Raster,
        PreviewKind::Html => return None,
    })
}

/// Whether the tab shows its preview now.
pub fn previewing(state: &FilesState, path: &str) -> bool {
    match file_kind(path) {
        None => false,
        Some(FileKind::Raster) => true,
        Some(_) => state.previews.choice.get(path).copied().unwrap_or(true),
    }
}

/// The widget id of the Markdown page and of each diagram's stage.
pub fn page_id() -> iced::widget::Id {
    iced::widget::Id::new("files-preview-page")
}

pub fn stage_id(index: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("files-diagram-{index}"))
}

#[derive(Debug, Clone)]
pub enum PreviewMsg {
    Show(bool),
    Built(String, u64, Box<Built>),
    Drawn(String, u64, usize, Drawn),
    Zoom(usize, f32),
    Fit(usize),
    SourceToggle(usize),
    Press(usize),
    Drag,
    Release,
    Wheel(usize, mouse::ScrollDelta),
    Retry(usize),
    ErrorLine(usize),
    Link(String),
    CopyText(String),
    AskDownload(bool),
    Download,
    Downloaded(Result<(), String>),
    CopyDiagram,
    SaveDiagram,
    Saved(String, usize, Result<(), String>),
}

fn wrap(message: PreviewMsg) -> Msg {
    Msg::Files(FilesMsg::Preview(message))
}

/// Starts a new page for the tab in front when its text or the theme changed.
pub fn follow(app: &mut App) -> Task<Msg> {
    let dark = !crate::ui::Look::new(crate::theme::palette_of(&app.settings)).light;
    let state = &mut app.files;
    let tabs = &state.tabs;
    let open = |path: &String| tabs.iter().any(|tab| &tab.path == path);
    state.previews.pages.retain(|path, _| open(path));
    state.previews.choice.retain(|path, _| open(path));
    if app.layout != Layout::Files {
        return Task::none();
    }
    let (Some(root), Some(path)) = (state.folder.clone(), state.active_path()) else {
        return Task::none();
    };
    let path = path.to_string();
    if !previewing(state, &path) {
        return Task::none();
    }
    state.editor_focus = false;
    state.find_open = false;
    let old = state.previews.pages.get(&path);
    // This runs after every message, so an unchanged text is compared in place and not copied.
    let same = old.is_some_and(|page| {
        let document = state.editors.get(&path);
        document.is_some_and(|document| document.editor.buffer().is(&page.source))
    });
    if same && old.is_some_and(|page| !page.stale && page.dark == dark) {
        return Task::none();
    }
    let Some(text) = source_of(state, &path) else {
        return Task::none();
    };
    if old.is_some_and(|page| !page.stale && page.dark == dark && *page.source == *text) {
        return Task::none();
    }
    state.previews.run += 1;
    let run = state.previews.run;
    let source: Arc<str> = text.into();
    let page = state.previews.pages.entry(path.clone()).or_default();
    page.source = source.clone();
    page.dark = dark;
    page.stale = false;
    page.run = run;
    let key = path.clone();
    Task::perform(async move { build(&root, &path, &source) }, move |built| {
        wrap(PreviewMsg::Built(key.clone(), run, Box::new(built)))
    })
}

/// The unsaved text of the tab, or nothing while it loads.
fn source_of(state: &FilesState, path: &str) -> Option<String> {
    if file_kind(path) == Some(FileKind::Raster) {
        return Some(String::new());
    }
    if let Some(document) = state.editors.get(path) {
        return Some(document.editor.text());
    }
    match &state.tabs.iter().find(|tab| tab.path == path)?.body {
        TabBody::Ready(file) if !file.lines.is_empty() => Some(file.lines.join("\n")),
        _ => None,
    }
}

/// Pictures on disk may have changed, so the pages that read them are built again.
pub fn disk_changed(state: &mut FilesState) {
    for (path, page) in &mut state.previews.pages {
        if matches!(
            file_kind(path),
            Some(FileKind::Raster | FileKind::Markdown | FileKind::PlantUml)
        ) {
            page.stale = true;
        }
    }
}

/// Keys of a tab that shows its preview: save and the diagram zoom.
pub fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if app.layout != Layout::Files || !modifiers.control() || modifiers.alt() {
        return None;
    }
    let path = app.files.active_path()?;
    if app.files.mode == FilesMode::SourceControl || !previewing(&app.files, path) {
        return None;
    }
    let Key::Character(value) = key else {
        return None;
    };
    if value.eq_ignore_ascii_case("s") && !modifiers.shift() {
        return Some(Task::done(Msg::Files(FilesMsg::SaveActive)));
    }
    let index = app.files.previews.selected;
    app.files.previews.pages.get(path)?.diagrams.get(index)?;
    let message = match value.as_str() {
        "0" => PreviewMsg::Fit(index),
        "+" | "=" => PreviewMsg::Zoom(index, 1.25),
        "-" => PreviewMsg::Zoom(index, 0.8),
        _ => return None,
    };
    Some(Task::done(wrap(message)))
}

pub(super) fn update(app: &mut App, message: PreviewMsg) -> Task<Msg> {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return background(app, message);
    };
    match message {
        PreviewMsg::Show(on) => {
            app.files.previews.choice.insert(path, on);
            app.files.editor_focus = !on;
        }
        PreviewMsg::Zoom(index, factor) => {
            with_diagram(app, &path, index, |d| d.zoom_by(factor));
        }
        PreviewMsg::Fit(index) => {
            with_diagram(app, &path, index, |d| d.zoom = 1.0);
            let start = AbsoluteOffset {
                x: Some(0.0),
                y: Some(0.0),
            };
            return iced::widget::operation::scroll_to(stage_id(index), start);
        }
        PreviewMsg::SourceToggle(index) => {
            with_diagram(app, &path, index, |d| d.source_shown = !d.source_shown);
        }
        PreviewMsg::Press(index) => {
            app.files.previews.selected = index;
            app.files.previews.drag = Some(app.cursor_position);
        }
        PreviewMsg::Release => app.files.previews.drag = None,
        PreviewMsg::Drag => {
            let (Some(from), index) = (app.files.previews.drag, app.files.previews.selected) else {
                return Task::none();
            };
            let to = app.cursor_position;
            app.files.previews.drag = Some(to);
            let moved = AbsoluteOffset {
                x: from.x - to.x,
                y: from.y - to.y,
            };
            return iced::widget::operation::scroll_by(stage_id(index), moved);
        }
        PreviewMsg::Wheel(index, delta) => return wheel(app, &path, index, delta),
        PreviewMsg::Retry(index) => {
            with_diagram(app, &path, index, |d| d.drawn = Drawn::Drawing);
            return diagram::redraw(app, &path, index);
        }
        PreviewMsg::ErrorLine(line) => return to_line(app, &path, line),
        PreviewMsg::Link(url) => {
            let Some(root) = app.files.folder.as_deref() else {
                return Task::none();
            };
            match resolve_inside(root, &path, &url) {
                Some(found) => return Task::done(Msg::Files(FilesMsg::Open(found, None))),
                None => {
                    app.files.notice = Some("That link is not a file of this project.".to_string())
                }
            }
        }
        PreviewMsg::CopyText(text) => return iced::clipboard::write(text),
        PreviewMsg::CopyDiagram => return diagram::copy(app, &path),
        PreviewMsg::SaveDiagram => return diagram::save(app, &path),
        other => return background(app, other),
    }
    Task::none()
}

/// The answers of the workers, which may arrive for a tab that is not in front.
fn background(app: &mut App, message: PreviewMsg) -> Task<Msg> {
    match message {
        PreviewMsg::Built(path, run, built) => {
            let Some(page) = app.files.previews.pages.get_mut(&path) else {
                return Task::none();
            };
            if page.run != run {
                return Task::none();
            }
            page.take(*built);
            let count = page.diagrams.len();
            return Task::batch((0..count).map(|index| diagram::redraw(app, &path, index)));
        }
        PreviewMsg::Drawn(path, run, index, drawn) => {
            if let Some(page) = app.files.previews.pages.get_mut(&path) {
                if let Some(diagram) = page.diagrams.get_mut(index).filter(|_| page.run == run) {
                    diagram.drawn = drawn;
                }
            }
        }
        PreviewMsg::AskDownload(ask) => app.files.previews.ask_download = ask,
        PreviewMsg::Download => {
            app.files.previews.ask_download = false;
            for diagram in all_diagrams(app) {
                if matches!(diagram.drawn, Drawn::NoJar { custom: false, .. }) {
                    diagram.downloading = true;
                    diagram.notice = None;
                }
            }
            return Task::perform(async { crate::plantuml::download() }, |result| {
                wrap(PreviewMsg::Downloaded(result))
            });
        }
        PreviewMsg::Downloaded(result) => {
            for diagram in all_diagrams(app) {
                if std::mem::take(&mut diagram.downloading) {
                    diagram.notice = result.clone().err();
                }
            }
            if result.is_ok() {
                for page in app.files.previews.pages.values_mut() {
                    page.stale = true;
                }
            }
        }
        PreviewMsg::Saved(path, index, result) => {
            with_diagram(app, &path, index, |d| d.notice = result.err());
        }
        _ => {}
    }
    Task::none()
}

fn all_diagrams(app: &mut App) -> impl Iterator<Item = &mut Diagram> {
    app.files
        .previews
        .pages
        .values_mut()
        .flat_map(|page| page.diagrams.iter_mut())
}

fn with_diagram(app: &mut App, path: &str, index: usize, change: impl FnOnce(&mut Diagram)) {
    let page = app.files.previews.pages.get_mut(path);
    if let Some(diagram) = page.and_then(|page| page.diagrams.get_mut(index)) {
        change(diagram);
    }
}

/// Ctrl and the wheel zoom; the wheel alone scrolls the zoomed stage, else the page.
fn wheel(app: &mut App, path: &str, index: usize, delta: mouse::ScrollDelta) -> Task<Msg> {
    let (x, y) = match delta {
        mouse::ScrollDelta::Lines { x, y } => (x * 60.0, y * 60.0),
        mouse::ScrollDelta::Pixels { x, y } => (x, y),
    };
    if app.files.editor_modifiers.control() {
        let factor = if y > 0.0 { 1.15 } else { 1.0 / 1.15 };
        with_diagram(app, path, index, |d| d.zoom_by(factor));
        return Task::none();
    }
    let zoomed = app
        .files
        .previews
        .pages
        .get(path)
        .and_then(|page| page.diagrams.get(index))
        .is_some_and(|diagram| diagram.zoom > 1.0);
    let alone = file_kind(path) != Some(FileKind::Markdown);
    let target = if zoomed || alone {
        stage_id(index)
    } else {
        page_id()
    };
    iced::widget::operation::scroll_by(target, AbsoluteOffset { x: -x, y: -y })
}

/// Shows the source with the caret on the line an error names.
fn to_line(app: &mut App, path: &str, line: usize) -> Task<Msg> {
    app.files.previews.choice.insert(path.to_string(), false);
    if let Some(document) = app.files.editors.get_mut(path) {
        let offset = document.editor.buffer().offset_of(dawsha_editor::Position {
            line: line.saturating_sub(1),
            column: 0,
        });
        document
            .editor
            .set_selections(dawsha_editor::Selections::at(offset));
    }
    super::explorer::open(app, path, Some(line))
}
