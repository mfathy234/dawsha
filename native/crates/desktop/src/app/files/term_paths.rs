//! What a file path in a terminal leads to: Ctrl+click and the menu of a right click.

use super::row_menu::absolute;
use super::{explorer, wrap};
use crate::app::{App, Layout, Msg};
use crate::file_actions::{run_file_action, FileAction};
use crate::file_links::{cached_segments, hyperlinked, FileRef};
use crate::files_ui::FilesMsg;
use iced::Task;
use std::path::Path;

/// One choice of the path menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathAct {
    Files,
    NewTab,
    Open,
    Reveal,
    Code,
    Copy,
    CopyRelative,
}

/// The file named under the pointer in this pane, with the folder it was found in.
pub(in crate::app) fn under_pointer(app: &App, pane: usize) -> Option<(String, FileRef)> {
    let (_, point) = app.hovered_cell().filter(|(index, _)| *index == pane)?;
    let pane = app.panes.get(pane)?;
    let folder = &pane.launch.as_ref()?.cwd;
    let raw = pane.snapshot.lines.get(point.row)?;
    let line = crate::pane::display_line(raw, pane.kind.prints_visual_order());
    let printed = hyperlinked(&app.file_link_cache, folder, pane, point.row);
    let hit = printed
        .into_iter()
        .find(|(start, end, _)| (*start..*end).contains(&point.col));
    if let Some((_, _, file)) = hit {
        return Some((folder.clone(), file));
    }
    let mut end = 0;
    cached_segments(&app.file_link_cache, folder, &line)?
        .iter()
        .find_map(|segment| {
            let start = end;
            end += segment.text.chars().count();
            let file = segment.link.as_ref()?;
            (start..end)
                .contains(&point.col)
                .then(|| (folder.clone(), file.clone()))
        })
}

/// Whether the output named a file that is not in the project.
pub fn is_outside(file: &FileRef) -> bool {
    Path::new(&file.path).is_absolute()
}

/// A file outside the project as its own folder and its name there.
fn placed(folder: String, file: FileRef) -> (String, FileRef) {
    let path = Path::new(&file.path);
    let apart = path
        .is_absolute()
        .then(|| Some((path.parent()?.to_str()?, path.file_name()?.to_str()?)))
        .flatten()
        .map(|(folder, name)| {
            (
                folder.replace('/', std::path::MAIN_SEPARATOR_STR),
                name.to_string(),
            )
        });
    match apart {
        Some((folder, path)) => (folder, FileRef { path, ..file }),
        None => (folder, file),
    }
}

/// Ctrl+click: a file outside the project opens in its own app, or is shown in Explorer when that could run it. In the
/// project, pictures and web pages go to the system viewer, everything else to Files. Ctrl+Shift+click always
/// chooses Files.
pub(in crate::app) fn click(app: &mut App, folder: String, file: FileRef) -> Task<Msg> {
    if !app.modifiers.command() {
        return Task::none();
    }
    let outside = is_outside(&file);
    let (folder, file) = placed(folder, file);
    if outside {
        return launch(app, folder, file.path, FileAction::OpenDefault);
    }
    let viewed = Path::new(&file.path)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|kind| {
            matches!(
                kind.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" | "html" | "htm"
            )
        });
    if viewed && !app.modifiers.shift() {
        return launch(app, folder, file.path, FileAction::OpenDefault);
    }
    super::open_file_link(app, folder, file)
}

pub(in crate::app) fn choose(
    app: &mut App,
    folder: String,
    file: FileRef,
    act: PathAct,
) -> Task<Msg> {
    let (folder, file) = placed(folder, file);
    match act {
        PathAct::Open => launch(app, folder, file.path, FileAction::OpenDefault),
        PathAct::Reveal => launch(app, folder, file.path, FileAction::Reveal),
        PathAct::Files | PathAct::NewTab => show(app, folder, file, act == PathAct::Files),
        PathAct::Code => {
            let action = FileAction::OpenVsCode {
                line: file.line,
                column: file.column,
            };
            launch(app, folder, file.path, action)
        }
        PathAct::Copy => {
            app.status = "Path copied".into();
            iced::clipboard::write(absolute(&folder, &file.path))
        }
        PathAct::CopyRelative => {
            app.status = "Relative path copied".into();
            iced::clipboard::write(file.path)
        }
    }
}

fn show(app: &mut App, folder: String, file: FileRef, preview: bool) -> Task<Msg> {
    app.layout = Layout::Files;
    app.files.set_folder(Some(folder));
    let shown = if preview {
        super::files_update(app, FilesMsg::OpenPreview(file.path.clone()))
    } else {
        Task::none()
    };
    Task::batch([
        shown,
        explorer::open_at(app, &file.path, file.line, file.column),
    ])
}

/// Runs a file action off the window's thread and says only why it failed.
fn launch(app: &App, folder: String, path: String, action: FileAction) -> Task<Msg> {
    let launcher = app.file_launcher.clone();
    crate::work::perform(
        async move { run_file_action(launcher.as_ref(), Path::new(&folder), Some(&path), &action) },
        |result| wrap(FilesMsg::PathRan(result)),
    )
}
