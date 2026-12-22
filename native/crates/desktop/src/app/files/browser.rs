//! Browser pane requests, profile preparation, and event-loop dispatch.

#[path = "browser/capture.rs"]
mod capture;
#[path = "browser/geometry.rs"]
mod geometry;
#[path = "browser/window_handle.rs"]
mod window_handle;

use crate::app::{App, Msg};
use crate::browser::{parse_browser_address, BrowserBounds};
use crate::files_ui::{BrowserMsg, FilesMsg};
use iced::{window, Task};

/// Applies one browser action while dropping answers from older requests.
pub(super) fn update(app: &mut App, message: BrowserMsg) -> Task<Msg> {
    match message {
        BrowserMsg::Address(value) => app.files.browser.address = value,
        BrowserMsg::Navigate => return navigate(app),
        BrowserMsg::Command(dawsha_browser::Operation::Close) => return close(app),
        BrowserMsg::Command(operation) => return command(app, operation),
        BrowserMsg::Bounds(bounds, visible) => return bounds_changed(app, bounds, visible),
        BrowserMsg::Event(id, event) => {
            if id != app.files.browser.request || !app.files.browser.open {
                return Task::none();
            }
            let navigating = matches!(&event, dawsha_browser::BrowserEvent::Navigating(_));
            match event {
                dawsha_browser::BrowserEvent::Navigating(url) => {
                    app.files.browser.url = url.clone();
                    app.files.browser.address = url;
                    app.files.browser.errors.clear();
                    app.files.browser.failure = None;
                }
                dawsha_browser::BrowserEvent::Title(title) => app.files.browser.title = title,
                dawsha_browser::BrowserEvent::ExternalLink(url) => {
                    return Task::perform(
                        async move { dawsha_browser::open_external(&url) },
                        move |result| {
                            Msg::Files(FilesMsg::Browser(BrowserMsg::PopupOpened(id, result)))
                        },
                    );
                }
                dawsha_browser::BrowserEvent::ConsoleError(line) => {
                    dawsha_browser::record_console_error(&mut app.files.browser.errors, &line)
                }
                dawsha_browser::BrowserEvent::Failure(failure) => {
                    app.files.browser.failure = Some(failure)
                }
                dawsha_browser::BrowserEvent::Picked(request, json) => {
                    if request != app.files.browser.pick_request {
                        return Task::none();
                    }
                    app.files.browser.picking = false;
                    if json == "null" {
                        app.files.browser.picked = None;
                    } else {
                        match dawsha_browser::read_picked_element(&json) {
                            Ok(element) => app.files.browser.picked = Some(element),
                            Err(error) => app.files.browser.failure = Some(error),
                        }
                    }
                }
            }
            if navigating && app.files.browser.picking {
                app.files.browser.picking = false;
                app.files.browser.picked = None;
                let request = app.files.browser.pick_request;
                app.files.browser.pick_request = request.wrapping_add(1);
                return dispatch(app, id, dawsha_browser::Operation::CancelPick(request));
            }
        }
        BrowserMsg::PopupOpened(id, result) => {
            if id == app.files.browser.request {
                if let Err(error) = result {
                    app.files.browser.failure = Some(error);
                }
            }
        }
        BrowserMsg::ProfileReady(id, result) => {
            if id != app.files.browser.request {
                return Task::none();
            }
            if let Err(error) = result {
                app.files.browser.opening = false;
                app.files.browser.failure = Some(error);
                return Task::none();
            }
            return create_child(app, id);
        }
        BrowserMsg::Created(id, result) => {
            if id != app.files.browser.request {
                if result.is_ok() {
                    return close_child(app.main_window, id, app.files.browser.request);
                }
                return Task::none();
            }
            app.files.browser.opening = false;
            match result {
                Ok(()) => {
                    app.files.browser.open = true;
                    if let Some(url) = app.files.browser.pending_url.take() {
                        let task = dispatch(app, id, dawsha_browser::Operation::Navigate(url));
                        if let Some(bounds) = app.files.browser.bounds {
                            let placement = bounds_changed(app, bounds, surface_visible(app));
                            return Task::batch([task, placement]);
                        }
                        return task;
                    }
                    if let Some(bounds) = app.files.browser.bounds {
                        return bounds_changed(app, bounds, surface_visible(app));
                    }
                }
                Err(error) => app.files.browser.failure = Some(error),
            }
        }
        BrowserMsg::CommandDone(id, result) => {
            if id == app.files.browser.request {
                if let Err(error) = result {
                    app.files.browser.failure = Some(error);
                }
                if !app.files.browser.clear_confirm
                    && app.files.mode == crate::files_ui::FilesMode::Browser
                {
                    return set_visible(app, true);
                }
            }
        }
        BrowserMsg::CloseDone(id, result) => {
            if id == app.files.browser.request {
                if let Err(error) = result {
                    app.files.browser.failure = Some(error);
                }
            }
        }
        BrowserMsg::AskClear => {
            app.files.browser.clear_confirm = true;
            return set_visible(app, false);
        }
        BrowserMsg::ClearChoice(confirmed) => {
            app.files.browser.clear_confirm = false;
            if confirmed {
                return dispatch(
                    app,
                    app.files.browser.request,
                    dawsha_browser::Operation::ClearSiteData(true),
                );
            }
            return set_visible(app, app.files.mode == crate::files_ui::FilesMode::Browser);
        }
        BrowserMsg::Pick(start) => {
            app.files.browser.picking = start;
            app.files.browser.picked = None;
            app.files.browser.failure = None;
            let request = app.files.browser.pick_request;
            app.files.browser.pick_request = request.wrapping_add(1);
            let operation = if start {
                dawsha_browser::Operation::Pick(request.wrapping_add(1))
            } else {
                dawsha_browser::Operation::CancelPick(request)
            };
            return dispatch(app, app.files.browser.request, operation);
        }
        BrowserMsg::OpenInstallPage => {
            return Task::perform(
                async {
                    dawsha_browser::open_external(
                        "https://developer.microsoft.com/microsoft-edge/webview2/",
                    )
                },
                |result| Msg::Files(FilesMsg::Browser(BrowserMsg::InstallPageOpened(result))),
            );
        }
        BrowserMsg::InstallPageOpened(result) => {
            if let Err(error) = result {
                app.files.browser.failure = Some(error);
            }
        }
        BrowserMsg::PickNote(note) => app.files.browser.pick_note = note,
        capture_message @ (BrowserMsg::SendPicked
        | BrowserMsg::PositionReady(..)
        | BrowserMsg::CaptureReady(..)
        | BrowserMsg::ScreenshotSaved(..)) => {
            return capture::update(app, capture_message);
        }
        BrowserMsg::DismissPicked => {
            app.files.browser.picked = None;
            app.files.browser.pick_note.clear();
        }
    }
    Task::none()
}

/// Creates the browser after the Browser Files mode is selected.
pub(super) fn ensure_open(app: &mut App) -> Task<Msg> {
    if app.files.browser.open {
        return set_visible(app, true);
    }
    if app.files.browser.opening {
        return Task::none();
    }
    if app.main_window.is_none() {
        app.files.browser.failure = Some("The window is not ready.".to_string());
        return Task::none();
    }
    app.files.browser.request = app.files.browser.request.wrapping_add(1);
    app.files.browser.opening = true;
    app.files.browser.failure = None;
    let request = app.files.browser.request;
    let profile = dawsha_browser::profile_directory(&dawsha_supervisor::paths::data_dir());
    Task::perform(
        async move { std::fs::create_dir_all(profile) },
        move |result| {
            Msg::Files(FilesMsg::Browser(BrowserMsg::ProfileReady(
                request,
                result.map_err(|error| format!("Could not prepare browser data: {error}")),
            )))
        },
    )
}

/// Hides the child while another Files mode covers its area.
pub(super) fn hide(app: &App) -> Task<Msg> {
    set_visible(app, false)
}

/// Whether the child page is currently in front of the Files pane and clear of dialogs.
pub(crate) fn surface_visible(app: &App) -> bool {
    app.files.mode == crate::files_ui::FilesMode::Browser
        && !app.files.browser.clear_confirm
        && !app.show_settings
        && !app.show_folders
        && !app.show_resume
        && !app.show_new
        && app.confirm_close.is_none()
        && app.confirm_bridge.is_none()
        && app.panel.accounts.confirm.is_none()
        && app.files.dialog.is_none()
        && !app.panel.skills.confirm_remove
        && app.panel.mcp.confirm_remove.is_none()
        && app.panel.mcp.form.is_none()
        && app.panel.recordings.confirm.is_none()
        && !app.update_confirm
        && app.delivery.ask.is_none()
        && app.delivery.cleanup.is_none()
        && app.delivery.item_choice.is_none()
        && app.branch_picker.is_none()
        && crate::app::confirm_name(app).is_none()
}

/// Reapplies the existing child rectangle after a window scale change.
pub(in crate::app) fn refresh_bounds(app: &mut App) -> Task<Msg> {
    app.files.browser.bounds.map_or_else(Task::none, |bounds| {
        bounds_changed(app, bounds, surface_visible(app))
    })
}

fn navigate(app: &mut App) -> Task<Msg> {
    let url = match parse_browser_address(&app.files.browser.address) {
        Ok(url) => url,
        Err(error) => {
            app.files.browser.failure = Some(error);
            return Task::none();
        }
    };
    app.files.browser.failure = None;
    if !app.files.browser.open {
        app.files.browser.pending_url = Some(url);
        return ensure_open(app);
    }
    dispatch(
        app,
        app.files.browser.request,
        dawsha_browser::Operation::Navigate(url),
    )
}

fn command(app: &App, operation: dawsha_browser::Operation) -> Task<Msg> {
    if !app.files.browser.open {
        return Task::none();
    }
    dispatch(app, app.files.browser.request, operation)
}

fn close(app: &mut App) -> Task<Msg> {
    let id = app.files.browser.request;
    app.files.browser.request = app.files.browser.request.wrapping_add(1);
    let current = app.files.browser.request;
    app.files.browser.open = false;
    app.files.browser.opening = false;
    app.files.browser.pending_url = None;
    app.files.browser.url.clear();
    app.files.browser.title.clear();
    app.files.browser.errors.clear();
    app.files.browser.failure = None;
    app.files.browser.clear_confirm = false;
    close_child(app.main_window, id, current)
}

fn create_child(app: &App, id: u64) -> Task<Msg> {
    let Some(window_id) = app.main_window else {
        return Task::done(Msg::Files(FilesMsg::Browser(BrowserMsg::Created(
            id,
            Err("The window is not ready.".to_string()),
        ))));
    };
    let profile = dawsha_browser::profile_directory(&dawsha_supervisor::paths::data_dir());
    let events = dawsha_browser::event_sender();
    window::run(window_id, move |window| {
        let handle = window_handle::Handle::new(window);
        dawsha_browser::create(id, &handle, &profile, events)?;
        Ok(())
    })
    .map(move |result| Msg::Files(FilesMsg::Browser(BrowserMsg::Created(id, result))))
}

fn dispatch(app: &App, id: u64, operation: dawsha_browser::Operation) -> Task<Msg> {
    let Some(window_id) = app.main_window else {
        return Task::none();
    };
    window::run(window_id, move |_| dawsha_browser::operate(id, operation)).map(move |result| {
        Msg::Files(FilesMsg::Browser(BrowserMsg::CommandDone(
            id,
            result.map(|_| ()),
        )))
    })
}

fn set_visible(app: &App, visible: bool) -> Task<Msg> {
    if !app.files.browser.open {
        return Task::none();
    }
    dispatch(
        app,
        app.files.browser.request,
        dawsha_browser::Operation::Visible(visible),
    )
}

fn bounds_changed(app: &mut App, bounds: BrowserBounds, requested_visible: bool) -> Task<Msg> {
    app.files.browser.bounds = Some(bounds);
    if !app.files.browser.open {
        return Task::none();
    }
    let scale = f64::from(app.files.browser.scale.max(0.1));
    let converted = geometry::physical_bounds(bounds, scale);
    let Some((x, y, width, height)) = converted else {
        app.files.browser.failure =
            Some("The browser pane is outside the window bounds.".to_string());
        return set_visible(app, false);
    };
    let operation = dawsha_browser::Operation::Bounds {
        x,
        y,
        width,
        height,
    };
    let visible = requested_visible
        && app.files.mode == crate::files_ui::FilesMode::Browser
        && !app.files.browser.clear_confirm;
    let cancel_pick = if !visible && app.files.browser.picking {
        app.files.browser.picking = false;
        app.files.browser.picked = None;
        let request = app.files.browser.pick_request;
        app.files.browser.pick_request = request.wrapping_add(1);
        Some(request)
    } else {
        None
    };
    let Some(window_id) = app.main_window else {
        return Task::none();
    };
    let id = app.files.browser.request;
    window::run(window_id, move |_| {
        dawsha_browser::operate(id, operation)?;
        if let Some(request) = cancel_pick {
            dawsha_browser::operate(id, dawsha_browser::Operation::CancelPick(request))?;
        }
        dawsha_browser::operate(id, dawsha_browser::Operation::Visible(visible))?;
        Ok(())
    })
    .map(move |result| Msg::Files(FilesMsg::Browser(BrowserMsg::CommandDone(id, result))))
}

fn close_child(window_id: Option<window::Id>, id: u64, current: u64) -> Task<Msg> {
    let Some(window_id) = window_id else {
        return Task::done(Msg::Files(FilesMsg::Browser(BrowserMsg::CloseDone(
            current,
            Err("The window is not ready to close the browser.".to_string()),
        ))));
    };
    window::run(window_id, move |_| {
        dawsha_browser::operate(id, dawsha_browser::Operation::Close).map(|_| ())
    })
    .map(move |result| Msg::Files(FilesMsg::Browser(BrowserMsg::CloseDone(current, result))))
}
