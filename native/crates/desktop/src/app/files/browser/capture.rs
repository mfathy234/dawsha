//! Element screenshot capture and handoff to the focused agent pane.

use crate::app::{App, Msg};
use crate::browser::BrowserBounds;
use crate::files_ui::{BrowserMsg, FilesMsg};
use iced::{window, Task};

/// Applies screenshot and send results while rejecting stale picker requests.
pub(super) fn update(app: &mut App, message: BrowserMsg) -> Task<Msg> {
    match message {
        BrowserMsg::SendPicked => send_picked(app),
        BrowserMsg::PositionReady(id, pick, position) => {
            if id != app.files.browser.request || pick != app.files.browser.pick_request {
                return Task::none();
            }
            let (Some(position), Some(element), Some(bounds)) = (
                position,
                app.files.browser.picked.as_ref(),
                app.files.browser.bounds,
            ) else {
                app.files.browser.failure =
                    Some("The page element is no longer available.".to_string());
                return Task::none();
            };
            let scale = f64::from(app.files.browser.scale.max(0.1));
            let Some(region) = capture_region(position, bounds, element.bounds, scale) else {
                app.files.browser.failure =
                    Some("The selected page area is outside the visible browser.".to_string());
                return Task::none();
            };
            Task::perform(
                async move { dawsha_browser::capture_region(region) },
                move |result| {
                    Msg::Files(FilesMsg::Browser(BrowserMsg::CaptureReady(
                        id, pick, result,
                    )))
                },
            )
        }
        BrowserMsg::CaptureReady(id, pick, result) => {
            if id != app.files.browser.request || pick != app.files.browser.pick_request {
                return Task::none();
            }
            let bytes = match result {
                Ok(bytes) => bytes,
                Err(error) => {
                    app.files.browser.failure = Some(error);
                    return Task::none();
                }
            };
            let profile = dawsha_browser::profile_directory(&dawsha_supervisor::paths::data_dir());
            Task::perform(
                async move { save_screenshot(&profile, id, pick, bytes) },
                move |result| {
                    Msg::Files(FilesMsg::Browser(BrowserMsg::ScreenshotSaved(
                        id, pick, result,
                    )))
                },
            )
        }
        BrowserMsg::ScreenshotSaved(id, pick, result) => {
            if id != app.files.browser.request || pick != app.files.browser.pick_request {
                return Task::none();
            }
            let path = match result {
                Ok(path) => path,
                Err(error) => {
                    app.files.browser.failure = Some(error);
                    return Task::none();
                }
            };
            send_picked_with_screenshot(app, &path)
        }
        _ => Task::none(),
    }
}

fn send_picked(app: &mut App) -> Task<Msg> {
    if app.files.browser.picked.is_none() {
        app.files.browser.failure = Some("Pick an element before sending it.".to_string());
        return Task::none();
    }
    if app.files.browser.pick_note.trim().is_empty() {
        app.files.browser.failure = Some("Add a note about what should change.".to_string());
        return Task::none();
    }
    let Some(window_id) = app.main_window else {
        app.files.browser.failure = Some("The window is not ready.".to_string());
        return Task::none();
    };
    let request = app.files.browser.request;
    let pick = app.files.browser.pick_request;
    window::position(window_id).map(move |position| {
        Msg::Files(FilesMsg::Browser(BrowserMsg::PositionReady(
            request, pick, position,
        )))
    })
}

fn send_picked_with_screenshot(app: &mut App, path: &str) -> Task<Msg> {
    let Some(element) = app.files.browser.picked.as_ref() else {
        app.files.browser.failure = Some("Pick an element before sending it.".to_string());
        return Task::none();
    };
    let Some(pane) = app.panes.get(app.focused) else {
        app.files.browser.failure =
            Some("Focus an agent pane before sending this element.".to_string());
        return Task::none();
    };
    if pane.kind.agent().is_none() || pane.ended() {
        app.files.browser.failure =
            Some("Focus a running agent pane before sending this element.".to_string());
        return Task::none();
    }
    let session = pane.snapshot.session;
    let kind = pane.kind;
    let message = format!(
        "{}\nscreenshot: {}",
        dawsha_browser::element_message(
            &app.files.browser.url,
            element,
            &app.files.browser.pick_note,
        ),
        path
    );
    let Some(bytes) = crate::chat::composer_bytes(&message) else {
        app.files.browser.failure = Some("The element note is empty.".to_string());
        return Task::none();
    };
    app.send(dawsha_core::message::Message::Input { session, bytes });
    app.files.browser.picked = None;
    app.files.browser.pick_note.clear();
    app.files.browser.failure = None;
    app.status = "Sent the picked element and screenshot path to the focused agent.".to_string();
    crate::app::chat::submit_later(session, kind)
}

fn capture_region(
    window: iced::Point,
    pane: BrowserBounds,
    element: dawsha_browser::PageBounds,
    scale: f64,
) -> Option<dawsha_browser::CaptureRegion> {
    if !scale.is_finite()
        || scale <= 0.0
        || ![element.x, element.y, element.width, element.height]
            .iter()
            .all(|value| value.is_finite())
        || element.width <= 0.0
        || element.height <= 0.0
    {
        return None;
    }
    let left = element.x.max(0.0);
    let top = element.y.max(0.0);
    let right = (element.x + element.width).min(pane.width);
    let bottom = (element.y + element.height).min(pane.height);
    if !right.is_finite() || !bottom.is_finite() || right <= left || bottom <= top {
        return None;
    }
    Some(dawsha_browser::CaptureRegion {
        x: rounded_i32((f64::from(window.x) + 8.0 + pane.x + left) * scale)?,
        y: rounded_i32((f64::from(window.y) + 32.0 + pane.y + top) * scale)?,
        width: rounded_u32((right - left) * scale)?,
        height: rounded_u32((bottom - top) * scale)?,
    })
}

fn save_screenshot(
    profile: &std::path::Path,
    browser_request: u64,
    pick_request: u64,
    bytes: Vec<u8>,
) -> Result<String, String> {
    use std::io::Write;

    let folder = profile.join("picks");
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("Could not prepare the browser screenshot folder: {error}"))?;
    let root = std::fs::canonicalize(profile)
        .map_err(|error| format!("Could not verify the browser screenshot folder: {error}"))?;
    let directory = std::fs::canonicalize(&folder)
        .map_err(|error| format!("Could not verify the browser screenshot folder: {error}"))?;
    if !directory.starts_with(&root) {
        return Err("The screenshot folder resolves outside the browser profile.".to_string());
    }
    let destination = directory.join(format!("element-{browser_request}-{pick_request}.png"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
        .map_err(|error| format!("Could not save the browser screenshot: {error}"))?;
    file.write_all(&bytes)
        .map_err(|error| format!("Could not save the browser screenshot: {error}"))?;
    let destination_text = destination.to_string_lossy();
    let shown = match destination_text.strip_prefix(r"\\?\") {
        Some(plain) => plain.to_string(),
        None => destination_text.to_string(),
    };
    Ok(shown)
}

fn rounded_i32(value: f64) -> Option<i32> {
    let rounded = value.round();
    if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return None;
    }
    Some(rounded as i32)
}

fn rounded_u32(value: f64) -> Option<u32> {
    let rounded = value.round();
    if rounded < 0.0 || rounded > f64::from(u32::MAX) {
        return None;
    }
    Some(rounded as u32)
}
