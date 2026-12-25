//! The dialog that picks a project's tile: letters, a symbol or a picture, and a colour.

use super::sidebar::SidebarMsg;
use super::{change_settings, sidebar_actions, App, Msg};
use crate::app::project_care::{Dialog, ProjectMsg};
use crate::frame::model::{monogram, project_color};
use crate::frame::project::{Project, INITIALS_KEY, LETTERS_KEY, SYMBOL_KEY};
use crate::project_picture::{self, Picture};
use crate::ui::project_icon::{symbol, SYMBOLS};
use iced::Task;
use serde_json::Value;

/// The id of the letters field, for focusing it.
pub const LETTERS_ID: &str = "icon-letters";

/// Which kind of tile the dialog is choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconTab {
    Letters,
    Symbol,
    Picture,
}

/// The choice being made; nothing is saved until Save.
#[derive(Debug, Clone, PartialEq)]
pub struct IconDraft {
    pub project: String,
    pub name: String,
    pub tab: IconTab,
    pub letters: String,
    /// A name from [`SYMBOLS`].
    pub symbol: &'static str,
    pub picture: Option<Picture>,
    /// The picture the folder itself has, once read.
    pub found: Option<Picture>,
    pub color: u32,
}

/// An action of the dialog.
#[derive(Debug, Clone)]
pub enum IconMsg {
    Open(String),
    Found(String, Option<Picture>),
    Tab(IconTab),
    Letters(String),
    Symbol(&'static str),
    Colour(u32),
    Browse,
    Picked(String, Result<Option<Picture>, String>),
    UseFound,
    Save,
}

fn send(msg: IconMsg) -> Msg {
    Msg::Sidebar(SidebarMsg::Project(ProjectMsg::Icon(msg)))
}

fn draft(app: &mut App) -> Option<&mut IconDraft> {
    match app.sidebar.project_care.dialog.as_mut() {
        Some(Dialog::Icon(draft)) => Some(draft),
        _ => None,
    }
}

/// The spellings of the project's folder the picture is kept under: the recent entry's first.
fn keys(app: &App, project: &Project) -> Vec<String> {
    let recent = app.settings.recent_folders.iter();
    let mut keys: Vec<String> = recent
        .filter(|recent| crate::recent::same(recent, &project.folder))
        .take(1)
        .cloned()
        .collect();
    if !keys.contains(&project.folder) {
        keys.push(project.folder.clone());
    }
    keys
}

fn open(app: &mut App, id: String) -> Task<Msg> {
    let Some(project) = sidebar_actions::find(app, &id) else {
        return Task::none();
    };
    let shown = keys(app, &project)
        .iter()
        .find_map(|key| app.home.icon_paths.get(key).cloned().flatten());
    let saved_symbol = project.saved_text(SYMBOL_KEY);
    let tab = if saved_symbol.and_then(symbol).is_some() {
        IconTab::Symbol
    } else if shown.is_some() && !project.initials() {
        IconTab::Picture
    } else {
        IconTab::Letters
    };
    let letters = project.saved_text(LETTERS_KEY).map(str::to_string);
    app.sidebar.project_care.dialog = Some(Dialog::Icon(Box::new(IconDraft {
        project: id.clone(),
        name: project.name.clone(),
        tab,
        letters: letters.unwrap_or_else(|| monogram(&project.name)),
        symbol: SYMBOLS
            .iter()
            .map(|(name, _)| *name)
            .find(|name| saved_symbol == Some(*name))
            .unwrap_or(SYMBOLS[0].0),
        picture: shown,
        found: None,
        color: project_color(&project.name, project.color.as_deref()),
    })));
    let folder = project.folder;
    crate::work::perform(
        async move {
            crate::project_icons::resolved_icon_path(&folder, None)
                .and_then(|path| project_picture::load(&path))
        },
        move |found| send(IconMsg::Found(id.clone(), found)),
    )
}

fn browse(app: &mut App) -> Task<Msg> {
    let Some(id) = draft(app).map(|draft| draft.project.clone()) else {
        return Task::none();
    };
    let Some(project) = sidebar_actions::find(app, &id) else {
        return Task::none();
    };
    let folder = project.folder;
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose a project icon")
                .set_directory(&folder)
                .add_filter("Images", &["png", "svg", "ico", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let chosen = file.path().to_string_lossy().into_owned();
            let path = crate::project_icons::validate_project_icon(&folder, &chosen)?;
            project_picture::load(&path)
                .map(Some)
                .ok_or_else(|| "That image could not be read.".to_string())
        },
        move |result| send(IconMsg::Picked(id.clone(), result)),
    )
}

/// Writes the tile keys of the project; None removes one.
fn write(app: &mut App, id: &str, letters: Option<String>, symbol: Option<&str>, plain: bool) {
    let symbol = symbol.map(str::to_string);
    sidebar_actions::change_project(app, id, |project| {
        let text = |value: Option<String>| value.map(Value::String);
        for (key, value) in [
            (INITIALS_KEY, plain.then_some(Value::Bool(true))),
            (LETTERS_KEY, text(letters)),
            (SYMBOL_KEY, text(symbol)),
        ] {
            match value {
                Some(value) => project.extra.insert(key.into(), value),
                None => project.extra.remove(key),
            };
        }
    });
}

/// Keeps `chosen` as the owner's own image, or forgets it; `shown` is what draws until the next read.
fn keep(app: &mut App, project: &Project, chosen: Option<String>, shown: Option<Picture>) {
    let keys = keys(app, project);
    for key in &keys {
        match &shown {
            Some(picture) => app
                .home
                .icon_paths
                .insert(key.clone(), Some(picture.clone())),
            None => app.home.icon_paths.remove(key),
        };
    }
    change_settings(app, |settings| {
        for key in &keys {
            settings.project_icons.remove(key);
        }
        if let (Some(path), Some(key)) = (chosen, keys.first()) {
            settings.project_icons.insert(key.clone(), path);
        }
    });
}

fn save(app: &mut App) {
    let Some(chosen) = draft(app).cloned() else {
        return;
    };
    let Some(project) = sidebar_actions::find(app, &chosen.project) else {
        app.sidebar.project_care.dialog = None;
        return;
    };
    let id = chosen.project.as_str();
    match chosen.tab {
        IconTab::Letters => {
            let typed = Some(chosen.letters).filter(|typed| !typed.is_empty());
            write(app, id, typed, None, true);
            keep(app, &project, None, None);
        }
        IconTab::Symbol => {
            write(app, id, None, Some(chosen.symbol), true);
            keep(app, &project, None, None);
        }
        IconTab::Picture => {
            let Some(picture) = chosen.picture else {
                return;
            };
            write(app, id, None, None, false);
            let found = chosen.found.is_some_and(|found| found.path == picture.path);
            let own = (!found).then(|| picture.path.clone());
            keep(app, &project, own, Some(picture));
        }
    }
    if chosen.color != project_color(&project.name, project.color.as_deref()) {
        sidebar_actions::change_project(app, id, |project| {
            project.color = Some(format!("#{:06x}", chosen.color));
        });
    }
    app.sidebar.project_care.dialog = None;
}

fn use_found(app: &mut App) {
    let Some(chosen) = draft(app).cloned() else {
        return;
    };
    if let Some(project) = sidebar_actions::find(app, &chosen.project) {
        write(app, &chosen.project, None, None, false);
        keep(app, &project, None, chosen.found);
    }
    app.sidebar.project_care.dialog = None;
}

/// Applies one action of the dialog.
pub(super) fn update(app: &mut App, msg: IconMsg) -> Task<Msg> {
    match msg {
        IconMsg::Open(id) => return open(app, id),
        IconMsg::Browse => return browse(app),
        IconMsg::Save => save(app),
        IconMsg::UseFound => use_found(app),
        IconMsg::Picked(id, result) => match result {
            Ok(Some(picture)) => {
                if let Some(draft) = draft(app).filter(|draft| draft.project == id) {
                    draft.picture = Some(picture);
                }
            }
            Ok(None) => {}
            Err(error) => app.status = error,
        },
        other => {
            if let Some(draft) = draft(app) {
                edit(draft, other);
            }
        }
    }
    Task::none()
}

fn edit(draft: &mut IconDraft, msg: IconMsg) {
    match msg {
        IconMsg::Found(id, found) if draft.project == id => {
            draft.picture = draft.picture.take().or_else(|| found.clone());
            draft.found = found;
        }
        IconMsg::Tab(tab) => draft.tab = tab,
        IconMsg::Letters(typed) => {
            draft.letters = typed.trim().to_uppercase().chars().take(2).collect();
        }
        IconMsg::Symbol(name) => draft.symbol = name,
        IconMsg::Colour(color) => draft.color = color,
        _ => {}
    }
}
