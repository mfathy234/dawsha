//! The background picture: choosing it, loading it off the window thread, and applying only the
//! answer to the latest request. Dragging the dim or the blur changes the picture at once and saves
//! the settings file once, on release.

use super::prefs::save_now;
use super::{change_settings, App, Msg};
use crate::background_image::{self, clamp_dim, Decoded, BLUR_MAX};
use iced::widget::image::Handle;
use iced::Task;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How long a slider rests before its value is saved. iced reports letting go only for the mouse,
/// so a value moved with the arrow keys is saved after this rest.
pub const SETTLE: Duration = Duration::from_millis(600);

/// A slider value that is shown but not saved yet.
#[derive(Debug, Clone, Copy)]
pub struct Unsaved {
    /// When it last moved.
    pub moved: Instant,
    /// Whether the blur moved, so the picture must be decoded again.
    pub blur: bool,
}

fn moved(app: &mut App, blur: bool) {
    let blur = blur || app.background_unsaved.is_some_and(|unsaved| unsaved.blur);
    app.background_unsaved = Some(Unsaved {
        moved: Instant::now(),
        blur,
    });
}

/// Saves a slider value that has rested for [`SETTLE`].
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    match app.background_unsaved {
        Some(unsaved) if now.saturating_duration_since(unsaved.moved) >= SETTLE => settle(app),
        _ => Task::none(),
    }
}

/// Saves the moved slider value once; a moved blur decodes the picture again.
fn settle(app: &mut App) -> Task<Msg> {
    let Some(unsaved) = app.background_unsaved.take() else {
        return Task::none();
    };
    save_now(app);
    let image = &app.settings.background_image;
    match (unsaved.blur && image.enabled, image.path.clone()) {
        (true, Some(path)) => start(app, path, Origin::Blur),
        _ => Task::none(),
    }
}

/// A picture that is decoded and ready to draw, with the file it came from.
#[derive(Debug, Clone)]
pub struct LoadedBackground {
    /// The file the picture was read from.
    pub path: String,
    /// The decoded pixels, shared with every frame that draws them.
    pub handle: Handle,
    /// The blur the pixels were made with.
    pub blur: u8,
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
    /// The blur the answer will have.
    pub blur: u8,
}

/// The rows of the Settings card, in the order Dawsha 1's theme picker shows them, with the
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

/// Opens the system picker with the image types Dawsha 1 offers.
pub(super) fn pick() -> Task<Msg> {
    crate::work::perform(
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
    let blur = app.settings.background_image.blur;
    app.background_load = Some(BackgroundLoad {
        request,
        path: path.clone(),
        origin,
        blur,
    });
    let file = PathBuf::from(&path);
    crate::work::perform(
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
                blur: load.blur,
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
    if !app.settings.background_image.enabled || app.background_load.is_some() {
        return Task::none();
    }
    let blur = app.settings.background_image.blur;
    match &app.background {
        None => restore(app),
        // The blur moved while the picture was hidden.
        Some(shown) if shown.blur != blur => {
            let path = shown.path.clone();
            start(app, path, Origin::Blur)
        }
        Some(_) => Task::none(),
    }
}

/// Moves the dim while the slider is dragged: the picture follows, nothing is saved yet.
pub(super) fn preview_dim(app: &mut App, dim: u8) {
    app.settings.background_image.dim = clamp_dim(dim);
    moved(app, false);
}

/// Moves the blur while the slider is dragged: nothing is decoded and nothing is saved yet.
pub(super) fn preview_blur(app: &mut App, blur: u8) {
    app.settings.background_image.blur = blur.min(BLUR_MAX);
    moved(app, true);
}

/// A slider was let go: its value is saved once.
pub(super) fn release(app: &mut App) -> Task<Msg> {
    settle(app)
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
    app.settings_screen = Default::default();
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

/// The Settings card rows that show now, in Dawsha 1's order with the error (when there is one)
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
