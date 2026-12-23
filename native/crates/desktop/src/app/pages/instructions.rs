//! The Instructions tab: the chosen project's instruction files and the text they share. The editor itself is the one
//! Settings uses.

use super::PageMsg;
use crate::app::{App, Layout, Msg};
use crate::instruction_files::{self, FileName, ReadResult};
use crate::shared_block;
use dawsha_core::local_path::is_local;
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;

pub const FILES: [FileName; 2] = [FileName::Claude, FileName::Agents];

/// A message of the Instructions tab.
#[derive(Debug, Clone)]
pub enum InstructionsMsg {
    Project(String),
    /// The two files of a folder, read for the preview.
    Read(String, Vec<(FileName, Result<ReadResult, String>)>),
    Shared(text_editor::Action),
    /// Whether a missing file is to be created.
    Create(usize, bool),
    Apply,
    Applied(String, Result<usize, String>),
}

/// What the Instructions tab has chosen.
#[derive(Default)]
pub struct InstructionsState {
    /// The folder whose files are shown.
    pub folder: Option<String>,
    /// The folder waiting for the discard question.
    pub pending: Option<String>,
    pub files: Vec<(FileName, Result<ReadResult, String>)>,
    pub shared: text_editor::Content,
    pub create: [bool; 2],
    pub applying: bool,
    pub applied: Option<Result<usize, String>>,
}

/// What Apply would do to one file, in words; the second value is whether it writes.
pub fn plan(
    file: &Result<ReadResult, String>,
    shared: &str,
    create: bool,
) -> (String, Option<String>) {
    let read = match file {
        Ok(read) => read,
        Err(error) => return (error.clone(), None),
    };
    if shared.trim().is_empty() {
        return ("nothing to apply, the shared text is empty".into(), None);
    }
    if !read.exists && !create {
        return ("missing, will not be created".into(), None);
    }
    match shared_block::apply(&read.content, shared) {
        Err(error) => (error, None),
        Ok(next) if read.exists && next == read.content => ("already up to date".into(), None),
        Ok(next) => {
            let word = if read.exists {
                "will be updated"
            } else {
                "will be created"
            };
            (word.into(), Some(next))
        }
    }
}

fn read_files(folder: &str) -> Vec<(FileName, Result<ReadResult, String>)> {
    FILES
        .into_iter()
        .map(|name| {
            let result = if is_local(Path::new(folder)) {
                instruction_files::read(Path::new(folder), name)
            } else {
                Err("That project folder is not on this computer.".to_string())
            };
            (name, result)
        })
        .collect()
}

/// Reads the two files again for the preview, and the rows of the editor.
pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.pages.instructions.folder.clone() else {
        return Task::none();
    };
    let rows = instruction_files::load(app);
    let read = folder.clone();
    let preview = crate::work::perform(async move { read_files(&read) }, move |files| {
        Msg::Page(PageMsg::Instructions(InstructionsMsg::Read(
            folder.clone(),
            files,
        )))
    });
    Task::batch([rows, preview])
}

pub(super) fn show(app: &mut App) -> Task<Msg> {
    if app.pages.instructions.folder.is_none() {
        let projects = crate::app::sidebar::projects(app);
        app.pages.instructions.folder = app
            .settings
            .folder
            .clone()
            .or_else(|| projects.first().map(|p| p.folder.clone()));
    }
    refresh(app)
}

/// Shows another project's files; the editor's state is left behind.
pub(crate) fn switch(app: &mut App, folder: String) -> Task<Msg> {
    app.instructions = instruction_files::State::default();
    app.pages.instructions = InstructionsState {
        folder: Some(folder),
        ..InstructionsState::default()
    };
    refresh(app)
}

fn apply(app: &mut App) -> Task<Msg> {
    let state = &mut app.pages.instructions;
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    if state.applying {
        return Task::none();
    }
    if instruction_files::is_dirty(&app.instructions) {
        if let Some(name) = app.instructions.editing {
            state.applied = Some(Err(format!(
                "Save or revert your edits to {} first.",
                name.as_str()
            )));
            return Task::none();
        }
    }
    let shared = state.shared.text();
    let writes: Vec<(FileName, String, Option<instruction_files::Stamp>)> = state
        .files
        .iter()
        .zip(state.create)
        .filter_map(|((name, file), create)| {
            let next = plan(file, &shared, create).1?;
            let stamp = file.as_ref().ok()?.stamp;
            Some((*name, next, stamp))
        })
        .collect();
    if writes.is_empty() {
        return Task::none();
    }
    state.applying = true;
    state.applied = None;
    let target = folder.clone();
    crate::work::perform(
        async move {
            let mut written = 0;
            for (name, content, stamp) in writes {
                instruction_files::save(Path::new(&target), name, &content, stamp, false)
                    .map_err(|error| error.message().to_string())?;
                written += 1;
            }
            Ok(written)
        },
        move |result| {
            Msg::Page(PageMsg::Instructions(InstructionsMsg::Applied(
                folder.clone(),
                result,
            )))
        },
    )
}

pub(super) fn update(app: &mut App, message: InstructionsMsg) -> Task<Msg> {
    match message {
        InstructionsMsg::Project(folder) => {
            if instruction_files::is_dirty(&app.instructions) {
                app.pages.instructions.pending = Some(folder);
                app.instructions.confirm_discard = true;
            } else {
                return switch(app, folder);
            }
        }
        InstructionsMsg::Read(folder, files) => {
            let state = &mut app.pages.instructions;
            if state.folder.as_ref() == Some(&folder) {
                if state.shared.text().trim().is_empty() {
                    let found = files
                        .iter()
                        .filter_map(|(_, file)| file.as_ref().ok())
                        .find_map(|read| shared_block::read(&read.content));
                    if let Some(found) = found {
                        state.shared = text_editor::Content::with_text(&found);
                    }
                }
                state.files = files;
            }
        }
        InstructionsMsg::Shared(action) => app.pages.instructions.shared.perform(action),
        InstructionsMsg::Create(index, on) => {
            if let Some(create) = app.pages.instructions.create.get_mut(index) {
                *create = on;
            }
        }
        InstructionsMsg::Apply => return apply(app),
        InstructionsMsg::Applied(folder, result) => {
            app.pages.instructions.applying = false;
            if app.layout == Layout::Projects
                && app.pages.instructions.folder.as_ref() == Some(&folder)
            {
                app.pages.instructions.applied = Some(result);
                if !instruction_files::is_dirty(&app.instructions) {
                    app.instructions.editing = None;
                }
                return refresh(app);
            }
        }
    }
    Task::none()
}
