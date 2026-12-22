//! The background picture: choosing it, loading it off the window thread, and applying only the
//! answer to the latest request. Dragging the dim or the blur changes the picture at once and saves
//! the settings file once, on release.

use super::prefs::save_now;
use super::{change_settings, App, Msg};
use crate::background_image::{self, clamp_dim, Decoded, BLUR_MAX};
use iced::widget::image::Handle;
use iced::Task;
use std::path::PathBuf;

/// A picture that is decoded and ready to draw, with the file it came from.
#[derive(Debug, Clone)]
pub struct LoadedBackground {
    /// The file the picture was read from.
    pub path: String,
    /// The decoded pixels, shared with every frame that draws them.
    pub handle: Handle,
}

/// Why a load was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The person picked the file in this window; a success saves it.
    Pick,
    /// The saved choice at start, so the window shows it.
    Restore,
    /// The blur was let go; the old picture stays until this one is ready.
    Blur,
}

/// A load in flight: the request it answers, the file, and why it was started.
#[derive(Debug, Clone)]
pub struct BackgroundLoad {
    /// The number the answer must carry to be applied.
    pub request: u64,
    /// The file being loaded.
    pub path: String,
    /// Why the load was started.
    pub origin: Origin,
}

/// The rows of the Settings card, in the order Electron's theme picker shows them, with the
/// preview last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardRow {
    /// "Show image behind terminals".
    Show,
    /// The file name with Choose and Remove.
    File,
    /// The message when the saved file could not be shown.
    Error,
    /// The dim slider.
    Dim,
    /// The blur slider.
    Blur,
    /// The picture, framed.
    Preview,
}

/// Opens the system picker with the image types Electron offers.
pub(super) fn pick() -> Task<Msg> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title("Choose a background image")
                .add_filter("Images", &background_image::PICKABLE_EXTENSIONS[..])
                .pick_file()
                .await
                .map(|file| file.path().display().to_string())
        },
        Msg::BackgroundPicked,
    )
}

/// Starts loading the file the person picked; a closed picker changes nothing.
pub(super) fn picked(app: &mut App, path: Option<String>) -> Task<Msg> {
    match path {
        Some(path) => start(app, path, Origin::Pick),
        None => Task::none(),
    }
}

/// Loads the picture the saved settings name, so the window shows it at start.
pub fn restore(app: &mut App) -> Task<Msg> {
    let image = &app.settings.background_image;
    match (image.enabled, image.path.clone()) {
        (true, Some(path)) => start(app, path, Origin::Restore),
        _ => Task::none(),
    }
}

fn start(app: &mut App, path: String, origin: Origin) -> Task<Msg> {
    app.background_request += 1;
    let request = app.background_request;
    app.background_load = Some(BackgroundLoad {
        request,
        path: path.clone(),
        origin,
    });
    let file = PathBuf::from(&path);
    let blur = app.settings.background_image.blur;
    Task::perform(
        async move {
            match tokio::task::spawn_blocking(move || background_image::load_blurred(&file, blur))
                .await
            {
                Ok(result) => result,
                Err(_) => Err("That file could not be read.".into()),
            }
        },
        move |result| Msg::BackgroundLoaded(request, result),
    )
}

/// Applies a load's answer when it belongs to the latest request still wanted; any other answer is dropped.
pub(super) fn loaded(app: &mut App, request: u64, result: Result<Decoded, String>) {
    let Some(load) = app.background_load.take_if(|load| load.request == request) else {
        return;
    };
    match result {
        Ok(decoded) => {
            app.background = Some(LoadedBackground {
                path: load.path.clone(),
                handle: Handle::from_rgba(decoded.width, decoded.height, decoded.rgba),
            });
            app.background_error = None;
            if load.origin == Origin::Pick {
                change_settings(app, |s| {
                    s.background_image.path = Some(load.path.clone());
                    s.background_image.enabled = true;
                });
            }
        }
        Err(message) => fail(app, &load, message),
    }
}

fn fail(app: &mut App, load: &BackgroundLoad, message: String) {
    match load.origin {
        Origin::Pick => {
            app.status = format!("The background image was not changed. {message}");
        }
        Origin::Blur => {
            app.status = format!("The background blur was not changed. {message}");
        }
        Origin::Restore => {
            app.background = None;
            app.status = format!(
                "The background image could not be shown, so Dawsha shows the plain background. {message}"
            );
            app.background_error = Some(message);
        }
    }
}

/// Shows or hides the picture; showing it again after a failed load tries the file once more.
pub(super) fn set_shown(app: &mut App, shown: bool) -> Task<Msg> {
    change_settings(app, |s| {
        s.background_image.enabled = shown && s.background_image.path.is_some();
    });
    if app.settings.background_image.enabled
        && app.background.is_none()
        && app.background_load.is_none()
    {
        return restore(app);
    }
    Task::none()
}

/// Moves the dim while the slider is dragged: the picture follows, nothing is saved yet.
pub(super) fn preview_dim(app: &mut App, dim: u8) {
    app.settings.background_image.dim = clamp_dim(dim);
}

/// The slider was let go: the dim is saved once.
pub(super) fn release_dim(app: &mut App) {
    save_now(app);
}

/// Moves the blur while the slider is dragged: nothing is decoded and nothing is saved yet.
pub(super) fn preview_blur(app: &mut App, blur: u8) {
    app.settings.background_image.blur = blur.min(BLUR_MAX);
}

/// The blur slider was let go: the blur is saved once and the picture is decoded again with it.
pub(super) fn release_blur(app: &mut App) -> Task<Msg> {
    save_now(app);
    match app.settings.background_image.path.clone() {
        Some(path) => start(app, path, Origin::Blur),
        None => Task::none(),
    }
}

/// Forgets the picture and any load in flight. The file itself is left where it is.
pub(super) fn remove(app: &mut App) {
    app.background_load = None;
    app.background = None;
    app.background_error = None;
    change_settings(app, |s| {
        s.background_image.path = None;
        s.background_image.enabled = false;
    });
}

/// Every way of closing Settings goes through here: a pick that has not loaded yet is dropped, so
/// it can never apply later. Other loads still finish, because their settings are already saved.
pub(super) fn close_settings(app: &mut App) {
    if app
        .background_load
        .as_ref()
        .is_some_and(|load| load.origin == Origin::Pick)
    {
        app.background_load = None;
        app.status =
            "The background image was not changed, because Settings closed before it loaded."
                .into();
    }
    app.show_settings = false;
}

/// The dim in percent when the picture is drawn behind the panes, or None when it is not.
pub fn shown_dim(app: &App) -> Option<u8> {
    let image = &app.settings.background_image;
    (image.enabled && app.background.is_some()).then_some(image.dim)
}

/// Whether Remove is offered: only when a file is chosen.
pub fn can_remove(app: &App) -> bool {
    app.settings.background_image.path.is_some()
}

/// The Settings card rows that show now, in Electron's order with the error (when there is one)
/// after the file and the preview last.
pub fn card_rows(app: &App) -> Vec<CardRow> {
    let mut rows = vec![CardRow::Show, CardRow::File];
    if app.background_error.is_some() {
        rows.push(CardRow::Error);
    }
    rows.extend([CardRow::Dim, CardRow::Blur]);
    if app.background.is_some() {
        rows.push(CardRow::Preview);
    }
    rows
}
