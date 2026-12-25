//! What the browser puts into agent sessions. Page text goes in only when the user presses a button, on one line with
//! every control character gone; a screenshot or the errors are never submitted.

use super::super::pr_watch::{insert_into_pane, type_into_pane};
use super::super::{App, Msg};
use crate::browser_ui::{BrowserMenu, BrowserMsg};
use crate::file_drop::{drop_paste_text_for_paths, ShellSyntax};
use dawsha_core::ids::SessionId;
use iced::Task;

const NO_SESSION: &str = "Open a session to send problems to.";
const GONE: &str = "That session is not open any more.";

fn folded(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

/// The running agent sessions of the Files project, with their names.
pub(crate) fn sessions(app: &App) -> Vec<(SessionId, String)> {
    let folder = app.files.folder.as_deref().map(folded);
    app.panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some() && !pane.ended())
        .filter(|pane| {
            folder.as_ref().is_none_or(|folder| {
                pane.launch.as_ref().is_some_and(|launch| {
                    let cwd = folded(&launch.cwd);
                    cwd == *folder || cwd.starts_with(&format!("{folder}/"))
                })
            })
        })
        .map(|pane| (pane.snapshot.session, pane.name.clone()))
        .collect()
}

fn pane_of(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|pane| {
        pane.snapshot.session == session && pane.kind.agent().is_some() && !pane.ended()
    })
}

pub(super) fn errors(app: &mut App) -> Task<Msg> {
    if app.browser.errors.is_empty() {
        app.status = "The page has logged no errors.".to_string();
        return Task::none();
    }
    let text = dawsha_browser::errors_message(&app.browser.url, &app.browser.errors);
    offer(app, text)
}

pub(super) fn screenshot(app: &mut App, path: &str, url: &str) -> Task<Msg> {
    offer(app, dawsha_browser::screenshot_message(path, url))
}

/// Puts `text` in the only session's prompt, or asks which one.
fn offer(app: &mut App, text: String) -> Task<Msg> {
    match sessions(app).as_slice() {
        [] => app.status = NO_SESSION.to_string(),
        [(only, _)] => return insert(app, *only, &text),
        _ => app.browser.menu = Some(BrowserMenu::Send(text)),
    }
    Task::none()
}

/// Types the text into the session without sending it, and brings that session to the front.
fn insert(app: &mut App, session: SessionId, text: &str) -> Task<Msg> {
    let Some(index) = pane_of(app, session) else {
        app.status = GONE.to_string();
        return Task::none();
    };
    match insert_into_pane(app, index, text) {
        Ok(name) => {
            app.status = format!("Added to {name}. Press Enter there to send it.");
            app.focused = index;
            super::super::update(app, Msg::Sessions(crate::app::sessions::SessionsMsg::Show))
        }
        Err(refusal) => {
            app.status = refusal;
            Task::none()
        }
    }
}

fn send_picked(app: &mut App) -> Task<Msg> {
    let Some(composer) = app.browser.composer.as_ref() else {
        return Task::none();
    };
    let Some(session) = composer
        .session
        .filter(|_| !composer.note.trim().is_empty())
    else {
        return Task::none();
    };
    let message = format!(
        "{}{}",
        drop_paste_text_for_paths(
            std::slice::from_ref(&composer.path),
            false,
            ShellSyntax::PowerShell
        ),
        dawsha_browser::element_message(&composer.url, &composer.element, &composer.note),
    );
    let Some(index) = pane_of(app, session) else {
        app.status = GONE.to_string();
        return Task::none();
    };
    let Some(task) = type_into_pane(app, index, &message) else {
        return Task::none();
    };
    app.browser.composer = None;
    app.status = "Sent the element and screenshot to the session.".to_string();
    task
}

/// The composer's and the menus' messages.
pub(super) fn update(app: &mut App, message: BrowserMsg) -> Task<Msg> {
    match message {
        BrowserMsg::SessionMenu => app.browser.menu = Some(BrowserMenu::Session),
        BrowserMsg::ChooseSession(session) => {
            app.browser.menu = None;
            if let Some(composer) = &mut app.browser.composer {
                composer.session = Some(session);
            }
        }
        BrowserMsg::SendPicked => return send_picked(app),
        BrowserMsg::DismissPicked => {
            app.browser.composer = None;
            app.browser.menu = None;
        }
        BrowserMsg::SendTo(session) => {
            if let Some(BrowserMenu::Send(text)) = app.browser.menu.take() {
                return insert(app, session, &text);
            }
        }
        BrowserMsg::CloseMenu => app.browser.menu = None,
        _ => {}
    }
    Task::none()
}
