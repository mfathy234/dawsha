//! Picking an element and taking pictures: each answer counts only while its request and address are current.

use super::{command, command_all, send, wrap, App, Msg};
use crate::browser_ui::{note_id, BrowserMsg, Composer};
use dawsha_browser::{Operation, Picked};
use iced::widget::{image, operation};
use iced::Task;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn toggle_pick(app: &mut App) -> Task<Msg> {
    if app.browser.picking {
        return cancel_pick(app);
    }
    let browser = &mut app.browser;
    if !browser.open || browser.url.is_empty() || browser.loading {
        return Task::none();
    }
    browser.composer = None;
    browser.menu = None;
    browser.failure = None;
    browser.picking = true;
    browser.focused = true;
    browser.pick_request = browser.pick_request.wrapping_add(1);
    browser.pick_url = browser.url.clone();
    browser.pick_folder = app.files.folder.clone();
    let request = app.browser.pick_request;
    command_all(app, vec![Operation::Focus, Operation::Pick(request)])
}

pub(super) fn cancel_pick(app: &mut App) -> Task<Msg> {
    if !app.browser.picking {
        return Task::none();
    }
    app.browser.picking = false;
    app.browser.focused = false;
    app.browser.pick_request = app.browser.pick_request.wrapping_add(1);
    command_all(app, vec![Operation::CancelPick, Operation::FocusWindow])
}

pub(super) fn escape(app: &mut App) -> Task<Msg> {
    if app.browser.picking {
        return cancel_pick(app);
    }
    if app.browser.menu.take().is_none() {
        app.browser.composer = None;
    }
    Task::none()
}

/// The page is changing: what was picked on it no longer describes it.
pub(super) fn forget_pick(app: &mut App) -> Task<Msg> {
    app.browser.composer = None;
    app.browser.menu = None;
    cancel_pick(app)
}

fn pick_is_current(app: &App, request: u64) -> bool {
    request == app.browser.pick_request && app.browser.url == app.browser.pick_url
}

pub(super) fn picked(
    app: &mut App,
    request: u64,
    result: Result<Option<Box<Picked>>, String>,
) -> Task<Msg> {
    if !app.browser.picking || !pick_is_current(app, request) {
        return Task::none();
    }
    app.browser.picking = false;
    app.browser.focused = false;
    let focus = command(app, Operation::FocusWindow);
    let picked = match result {
        Ok(Some(picked)) => picked,
        Ok(None) => return focus,
        Err(error) => {
            app.browser.failure = Some(error);
            return focus;
        }
    };
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    let png = picked.png.clone();
    let save = crate::work::perform(
        async move { save_png(folder, "element", &png) },
        move |path| wrap(BrowserMsg::PickSaved(request, path, picked.clone())),
    );
    Task::batch([focus, save])
}

pub(super) fn pick_saved(
    app: &mut App,
    request: u64,
    path: Result<String, String>,
    picked: Picked,
) -> Task<Msg> {
    if !pick_is_current(app, request) || !crate::view::browser_in_front(app) {
        return Task::none();
    }
    let path = match path {
        Ok(path) => path,
        Err(error) => {
            app.browser.failure = Some(error);
            return Task::none();
        }
    };
    let session = send::sessions(app).first().map(|(session, _)| *session);
    app.browser.composer = Some(Composer {
        element: picked.element,
        url: app.browser.url.clone(),
        path,
        preview: image::Handle::from_bytes(picked.png),
        note: String::new(),
        session,
    });
    operation::focus(note_id())
}

pub(super) fn captured(app: &mut App, request: u64, result: Result<Vec<u8>, String>) -> Task<Msg> {
    if request != app.browser.shot_request {
        return Task::none();
    }
    let png = match result {
        Ok(png) => png,
        Err(error) => {
            app.browser.failure = Some(error);
            return Task::none();
        }
    };
    let url = app.browser.url.clone();
    let folder = std::env::temp_dir().join("dawsha-browser");
    crate::work::perform(async move { save_png(folder, "page", &png) }, move |path| {
        wrap(BrowserMsg::ShotSaved(request, url.clone(), path))
    })
}

/// Writes a new picture file, never over another one, and returns its path.
fn save_png(folder: PathBuf, kind: &str, png: &[u8]) -> Result<String, String> {
    let failed = |error: std::io::Error| format!("Could not save the browser screenshot: {error}");
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let path = folder.join(format!("{kind}-{}-{stamp}.png", std::process::id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(png))
        .map_err(failed)?;
    Ok(path.to_string_lossy().into_owned())
}
