//! The built-in browser's update, and the one place that tells the native page where it is and whether it shows.
//! The page is a child window drawn over iced, so it is shown only while nothing else would be drawn over its room.

mod pick;
mod send;

use pick::{cancel_pick, captured, escape, forget_pick, pick_saved, picked, toggle_pick};
pub(crate) use send::sessions;

use super::{App, Msg};
use crate::browser_ui::{BrowserMsg, BrowserUiState};
use dawsha_browser::{BrowserEvent, Operation};
use iced::{window, Rectangle, Task};

const WEBVIEW_PAGE: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
const REFUSED: &str = "Only http and https addresses can be opened.";
/// Smaller than this and the page is not worth showing.
const MIN_PAGE: f32 = 8.0;

fn wrap(message: BrowserMsg) -> Msg {
    Msg::Browser(message)
}

/// Where the page belongs and whether it shows, worked out from the window's state alone.
pub fn wanted(app: &App) -> Option<(Rectangle, bool)> {
    let browser = &app.browser;
    let stage = browser.stage.filter(|_| browser.open)?;
    let stage = crate::view::beside_pip(app, stage);
    let visible = !browser.url.is_empty()
        && stage.width > MIN_PAGE
        && stage.height > MIN_PAGE
        && crate::view::browser_in_front(app);
    Some((stage, visible))
}

/// Brings the native page up to date, after every message. It sends only what changed, so the answer to what it sent
/// sends nothing more.
pub(super) fn sync(app: &mut App) -> Task<Msg> {
    let cancel = if app.browser.picking
        && (!crate::view::browser_in_front(app) || app.browser.pick_folder != app.files.folder)
    {
        cancel_pick(app)
    } else {
        Task::none()
    };
    let want = wanted(app);
    let Some((stage, visible)) = want.filter(|_| want != app.browser.shown) else {
        return cancel;
    };
    app.browser.shown = want;
    let mut operations = Vec::new();
    if visible {
        operations.push(Operation::Bounds {
            x: stage.x,
            y: stage.y,
            width: stage.width,
            height: stage.height,
        });
    } else if app.browser.focused {
        app.browser.focused = false;
        operations.push(Operation::FocusWindow);
    }
    operations.push(Operation::Visible(visible));
    Task::batch([cancel, run(app, operations)])
}

/// Runs operations on the window thread, which owns the view.
fn run(app: &App, operations: Vec<Operation>) -> Task<Msg> {
    let (Some(window_id), id) = (app.main_window, app.browser.request) else {
        return Task::none();
    };
    window::run(window_id, move |_| {
        operations
            .into_iter()
            .try_for_each(|operation| dawsha_browser::operate(id, operation))
    })
    .map(move |result| wrap(BrowserMsg::CommandDone(id, result)))
}

fn command(app: &App, operation: Operation) -> Task<Msg> {
    if !app.browser.open {
        return Task::none();
    }
    run(app, vec![operation])
}

/// Applies one browser message, dropping answers to requests that are no longer the latest.
pub(super) fn update(app: &mut App, message: BrowserMsg) -> Task<Msg> {
    match message {
        BrowserMsg::Address(address) => {
            app.browser.address = address;
            app.browser.typing = true;
            app.files.editor_focus = false;
        }
        BrowserMsg::Navigate => return navigate(app),
        BrowserMsg::Back => return step(app, Operation::Back),
        BrowserMsg::Forward => return step(app, Operation::Forward),
        BrowserMsg::Reload => return step(app, Operation::Reload),
        BrowserMsg::DevTools => return command(app, Operation::DevTools),
        BrowserMsg::Screenshot => {
            app.browser.shot_request = app.browser.shot_request.wrapping_add(1);
            return command(app, Operation::Screenshot(app.browser.shot_request));
        }
        BrowserMsg::SendErrors => return send::errors(app),
        BrowserMsg::Close => return close(app),
        BrowserMsg::Pick => return toggle_pick(app),
        BrowserMsg::Stage(stage) => app.browser.stage = Some(stage),
        BrowserMsg::ClickedOutside => {
            app.browser.focused = false;
            return command(app, Operation::FocusWindow);
        }
        BrowserMsg::Escape => return escape(app),
        BrowserMsg::Event(id, event) => {
            if id >= super::html_view::FIRST_ID {
                return super::html_view::event(app, id, event);
            }
            if id == app.browser.request && app.browser.open {
                return page_event(app, event);
            }
        }
        BrowserMsg::Prepared(id, result) => return prepared(app, id, result),
        BrowserMsg::Created(id, result) => return created(app, id, result),
        BrowserMsg::CommandDone(id, result) => {
            if let (true, Err(error)) = (id == app.browser.request, result) {
                app.browser.failure = Some(error);
            }
        }
        BrowserMsg::PickSaved(request, path, picked) => {
            return pick_saved(app, request, path, *picked);
        }
        BrowserMsg::ShotSaved(request, url, path) => {
            if request == app.browser.shot_request && app.browser.open {
                match path {
                    Ok(path) => return send::screenshot(app, &path, &url),
                    Err(error) => app.browser.failure = Some(error),
                }
            }
        }
        BrowserMsg::Note(note) => {
            app.files.editor_focus = false;
            if let Some(composer) = &mut app.browser.composer {
                composer.note = note;
            }
        }
        BrowserMsg::InstallWebView => {
            return Task::done(Msg::OpenExternal(WEBVIEW_PAGE.to_string()));
        }
        message => return send::update(app, message),
    }
    Task::none()
}

fn step(app: &mut App, operation: Operation) -> Task<Msg> {
    app.browser.typing = false;
    command(app, operation)
}

fn navigate(app: &mut App) -> Task<Msg> {
    let url = match dawsha_browser::parse_browser_address(&app.browser.address) {
        Ok(url) => url,
        Err(error) => {
            app.browser.failure = Some(error);
            return Task::none();
        }
    };
    let browser = &mut app.browser;
    browser.errors.clear();
    browser.failure = None;
    browser.typing = false;
    browser.address = url.clone();
    if browser.open {
        return command(app, Operation::Navigate(url));
    }
    browser.pending = Some(url);
    if browser.opening {
        return Task::none();
    }
    create(app)
}

fn create(app: &mut App) -> Task<Msg> {
    if app.main_window.is_none() {
        app.browser.failure = Some("The window is not ready.".to_string());
        return Task::none();
    }
    app.browser.request = app.browser.request.wrapping_add(1);
    app.browser.opening = true;
    let id = app.browser.request;
    let profile = dawsha_browser::profile_directory(&dawsha_supervisor::paths::data_dir());
    crate::work::perform(
        async move {
            std::fs::create_dir_all(profile)
                .map_err(|error| format!("Could not prepare browser data: {error}"))
        },
        move |result| wrap(BrowserMsg::Prepared(id, result)),
    )
}

fn prepared(app: &mut App, id: u64, result: Result<(), String>) -> Task<Msg> {
    if id != app.browser.request || !app.browser.opening {
        return Task::none();
    }
    let (Ok(()), Some(window_id)) = (&result, app.main_window) else {
        app.browser.opening = false;
        app.browser.failure = result.err();
        return Task::none();
    };
    let profile = dawsha_browser::profile_directory(&dawsha_supervisor::paths::data_dir());
    window::run(window_id, move |window| {
        dawsha_browser::create(id, &Handle(window), &profile)
    })
    .map(move |result| wrap(BrowserMsg::Created(id, result)))
}

/// Lends iced's window handle to the web view builder for one callback.
struct Handle<'a>(&'a dyn window::Window);

impl window::raw_window_handle::HasWindowHandle for Handle<'_> {
    fn window_handle(
        &self,
    ) -> Result<window::raw_window_handle::WindowHandle<'_>, window::raw_window_handle::HandleError>
    {
        self.0.window_handle()
    }
}

fn created(app: &mut App, id: u64, result: Result<(), String>) -> Task<Msg> {
    if id != app.browser.request {
        let Some(window_id) = app.main_window.filter(|_| result.is_ok()) else {
            return Task::none();
        };
        // Closed while it was being made.
        return window::run(window_id, move |_| {
            dawsha_browser::operate(id, Operation::Close)
        })
        .map(move |result| wrap(BrowserMsg::CommandDone(id, result)));
    }
    app.browser.opening = false;
    if let Err(error) = result {
        app.browser.pending = None;
        app.browser.failure = Some(error);
        return Task::none();
    }
    app.browser.open = true;
    app.browser.shown = None;
    match app.browser.pending.take() {
        Some(url) => command(app, Operation::Navigate(url)),
        None => Task::none(),
    }
}

/// Closing forgets the page, the pick, the note and the address; request numbers keep rising.
fn close(app: &mut App) -> Task<Msg> {
    let task = command(app, Operation::Close);
    let old = &app.browser;
    app.browser = BrowserUiState {
        request: old.request.wrapping_add(1),
        pick_request: old.pick_request.wrapping_add(1),
        shot_request: old.shot_request.wrapping_add(1),
        stage: old.stage,
        ..BrowserUiState::default()
    };
    task
}

fn command_all(app: &App, operations: Vec<Operation>) -> Task<Msg> {
    if !app.browser.open {
        return Task::none();
    }
    run(app, operations)
}

fn page_event(app: &mut App, event: BrowserEvent) -> Task<Msg> {
    let browser = &mut app.browser;
    match event {
        BrowserEvent::Navigating(_) => {
            browser.loading = true;
            browser.failure = None;
            return forget_pick(app);
        }
        BrowserEvent::Address { url, back, forward } => {
            let url = if url == "about:blank" {
                String::new()
            } else {
                url
            };
            browser.back = back;
            browser.forward = forward;
            if !browser.typing {
                browser.address = url.clone();
            }
            if browser.url != url {
                browser.url = url;
                return forget_pick(app);
            }
        }
        BrowserEvent::Loaded(failed) => {
            browser.loading = false;
            if let Some((url, fault)) = failed {
                let line = format!("Failed to load {url}: {fault}");
                dawsha_browser::record_console_error(&mut browser.errors, &line);
                browser.failure = Some(format!("Could not load this page: {fault}"));
            }
        }
        BrowserEvent::Title(title) => browser.title = title,
        BrowserEvent::Refused => browser.failure = Some(REFUSED.to_string()),
        BrowserEvent::ExternalLink(url) => return Task::done(Msg::OpenExternal(url)),
        BrowserEvent::ConsoleError(line) => {
            dawsha_browser::record_console_error(&mut browser.errors, &line);
        }
        BrowserEvent::Picked(request, result) => return picked(app, request, result),
        BrowserEvent::Captured(request, result) => return captured(app, request, result),
        BrowserEvent::Focused => {
            browser.focused = true;
            browser.typing = false;
        }
    }
    Task::none()
}
