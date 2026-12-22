//! The background picture in the window: a saved picture that cannot be read falls back to the
//! plain background with one message, late answers never replace a newer choice, Remove forgets
//! the picture but keeps the file, and a late answer after Settings closed is dropped.

use dawsha_desktop::app::background::{self, CardRow};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::background_image;
use dawsha_desktop::settings::{BackgroundImage, Settings};
use image::{Rgba, RgbaImage};
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-background-app-{name}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
}

fn write_png(path: &Path) {
    RgbaImage::from_pixel(8, 4, Rgba([200, 30, 30, 255]))
        .save_with_format(path, image::ImageFormat::Png)
        .expect("a png file");
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app
}

fn pending_request(app: &App) -> u64 {
    app.background_load
        .as_ref()
        .expect("a load is waiting")
        .request
}

#[test]
fn a_saved_picture_that_is_missing_falls_back_with_one_message() {
    let dir = temp_dir("missing");
    let missing = dir.join("gone.png").display().to_string();
    let mut app = app();
    app.settings.background_image = BackgroundImage {
        enabled: true,
        path: Some(missing.clone()),
        dim: 70,
        blur: 0,
    };
    let _ = background::restore(&mut app);
    let request = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, background_image::load(Path::new(&missing))),
    );
    assert!(app.background.is_none());
    assert_eq!(
        app.background_error.as_deref(),
        Some("That file could not be read.")
    );
    assert!(app.status.contains("plain background"), "{}", app.status);
    assert!(app.status.contains("That file could not be read."));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_late_answer_never_replaces_a_newer_choice() {
    let dir = temp_dir("late");
    let first = dir.join("first.png");
    let second = dir.join("second.png");
    write_png(&first);
    write_png(&second);
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(first.display().to_string())),
    );
    let old = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(second.display().to_string())),
    );
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(old, background_image::load(&first)),
    );
    assert!(app.background.is_none(), "the older answer was applied");
    assert_eq!(app.settings.background_image.path, None);
    let newest = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(newest, background_image::load(&second)),
    );
    assert_eq!(
        app.settings.background_image.path.as_deref(),
        Some(second.display().to_string().as_str())
    );
    assert!(app.settings.background_image.enabled);
    assert_eq!(
        app.background.as_ref().map(|b| b.path.as_str()),
        Some(second.display().to_string().as_str())
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn closing_settings_drops_a_pick_that_has_not_loaded() {
    let dir = temp_dir("close");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    app.show_settings = true;
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(picture.display().to_string())),
    );
    let request = pending_request(&app);
    let _ = update(&mut app, Msg::ToggleSettings);
    assert!(!app.show_settings);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, background_image::load(&picture)),
    );
    assert!(app.background.is_none());
    assert_eq!(app.settings.background_image.path, None);
    assert!(app.status.contains("Settings closed"), "{}", app.status);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_picture_that_cannot_be_used_leaves_the_current_one_alone() {
    let dir = temp_dir("refuse");
    let text = dir.join("notes.png");
    std::fs::write(&text, "not a picture").expect("a file");
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(text.display().to_string())),
    );
    let request = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, background_image::load(&text)),
    );
    assert_eq!(app.settings.background_image, BackgroundImage::default());
    assert_eq!(
        app.status,
        "The background image was not changed. Use a PNG, JPG, WebP, GIF or BMP image."
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn remove_forgets_the_picture_and_keeps_the_file() {
    let dir = temp_dir("remove");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(picture.display().to_string())),
    );
    let request = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, background_image::load(&picture)),
    );
    assert!(app.background.is_some());
    let _ = update(&mut app, Msg::RemoveBackground);
    assert!(app.background.is_none());
    assert_eq!(app.settings.background_image, BackgroundImage::default());
    assert!(picture.exists(), "Remove must not delete the file");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn showing_a_picture_needs_a_path() {
    let mut app = app();
    let _ = update(&mut app, Msg::SetBackgroundShown(true));
    assert!(!app.settings.background_image.enabled);
}

#[test]
fn dim_is_kept_between_zero_and_ninety() {
    let mut app = app();
    let _ = update(&mut app, Msg::PreviewBackgroundDim(120));
    assert_eq!(app.settings.background_image.dim, 90);
    let _ = update(&mut app, Msg::PreviewBackgroundDim(0));
    assert_eq!(app.settings.background_image.dim, 0);
}

fn chosen_picture(app: &mut App, picture: &Path) {
    let _ = update(
        app,
        Msg::BackgroundPicked(Some(picture.display().to_string())),
    );
    let request = pending_request(app);
    let _ = update(
        app,
        Msg::BackgroundLoaded(request, background_image::load(picture)),
    );
}

#[test]
fn dragging_the_dim_follows_the_picture_and_saves_the_file_once_on_release() {
    let dir = temp_dir("dim-save");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let settings_file = dir.join("settings.json");
    let mut app = app();
    app.settings_file = Some(settings_file.clone());
    chosen_picture(&mut app, &picture);
    let _ = update(&mut app, Msg::PreviewBackgroundDim(50));
    let _ = update(&mut app, Msg::PreviewBackgroundDim(51));
    let _ = update(&mut app, Msg::PreviewBackgroundDim(52));
    assert_eq!(background::shown_dim(&app), Some(52));
    let before_release = std::fs::read_to_string(&settings_file).expect("saved by the pick");
    assert!(
        !before_release.contains("\"dim\": 52"),
        "the file is written only on release"
    );
    let _ = update(&mut app, Msg::ReleaseBackgroundDim);
    let saved = std::fs::read_to_string(&settings_file).expect("the settings file");
    assert!(saved.contains("\"dim\": 52"), "{saved}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_blur_change_starts_one_load_on_release_and_the_old_picture_stays_until_then() {
    let dir = temp_dir("blur");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    chosen_picture(&mut app, &picture);
    let _ = update(&mut app, Msg::PreviewBackgroundBlur(10));
    assert!(app.background_load.is_none(), "dragging starts no load");
    assert_eq!(app.settings.background_image.blur, 10);
    let old = app.background_request;
    let _ = update(&mut app, Msg::ReleaseBackgroundBlur);
    let new = pending_request(&app);
    assert_ne!(old, new);
    assert!(
        app.background.is_some(),
        "the old picture stays while the new one loads"
    );
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(old, background_image::load(&picture)),
    );
    assert_eq!(pending_request(&app), new, "an older answer is dropped");
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(new, background_image::load(&picture)),
    );
    assert!(app.background_load.is_none());
    assert!(app.background.is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_failed_blur_change_keeps_the_picture_and_says_so() {
    let dir = temp_dir("blur-fail");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    chosen_picture(&mut app, &picture);
    let _ = update(&mut app, Msg::PreviewBackgroundBlur(10));
    let _ = update(&mut app, Msg::ReleaseBackgroundBlur);
    let request = pending_request(&app);
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, Err("That file could not be read.".into())),
    );
    assert!(app.background.is_some());
    assert!(
        app.status
            .starts_with("The background blur was not changed."),
        "{}",
        app.status
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn every_way_of_closing_settings_drops_a_pick_that_is_still_loading() {
    let dir = temp_dir("close-all");
    let picture = dir.join("wall.png");
    write_png(&picture);
    for close in [
        Msg::ToggleSettings,
        Msg::ToggleResume,
        Msg::ToggleFolders,
        Msg::ToggleNew,
        Msg::ToggleMore,
    ] {
        let mut app = app();
        app.show_settings = true;
        let _ = update(
            &mut app,
            Msg::BackgroundPicked(Some(picture.display().to_string())),
        );
        assert!(app.background_load.is_some());
        let _ = update(&mut app, close.clone());
        assert!(!app.show_settings, "{close:?} should close Settings");
        assert!(app.background_load.is_none(), "{close:?} kept the pick");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_card_rows_follow_electrons_order_and_the_preview_comes_last() {
    let dir = temp_dir("rows");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    assert_eq!(
        background::card_rows(&app),
        vec![CardRow::Show, CardRow::File, CardRow::Dim, CardRow::Blur]
    );
    assert!(!background::can_remove(&app));
    chosen_picture(&mut app, &picture);
    assert!(background::can_remove(&app));
    app.background_error = Some("That file could not be read.".into());
    assert_eq!(
        background::card_rows(&app),
        vec![
            CardRow::Show,
            CardRow::File,
            CardRow::Error,
            CardRow::Dim,
            CardRow::Blur,
            CardRow::Preview
        ]
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_value_moved_with_the_keys_is_saved_after_a_rest() {
    let dir = temp_dir("keys");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let settings_file = dir.join("settings.json");
    let mut app = app();
    app.settings_file = Some(settings_file.clone());
    chosen_picture(&mut app, &picture);
    let _ = update(&mut app, Msg::PreviewBackgroundBlur(7));
    let _ = update(&mut app, Msg::PreviewBackgroundDim(40));
    let _ = update(&mut app, Msg::Tick);
    assert!(app.background_unsaved.is_some(), "still moving");
    std::thread::sleep(background::SETTLE);
    let _ = update(&mut app, Msg::Tick);
    let saved = std::fs::read_to_string(&settings_file).expect("the settings file");
    assert!(
        saved.contains("\"dim\": 40") && saved.contains("\"blur\": 7"),
        "{saved}"
    );
    assert_eq!(app.background_load.as_ref().map(|load| load.blur), Some(7));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_blur_moved_while_the_picture_is_hidden_is_applied_when_it_shows() {
    let dir = temp_dir("hidden-blur");
    let picture = dir.join("wall.png");
    write_png(&picture);
    let mut app = app();
    chosen_picture(&mut app, &picture);
    let _ = update(&mut app, Msg::SetBackgroundShown(false));
    let _ = update(&mut app, Msg::PreviewBackgroundBlur(9));
    let _ = update(&mut app, Msg::ReleaseBackgroundBlur);
    assert!(app.background_load.is_none(), "nothing is shown");
    let _ = update(&mut app, Msg::SetBackgroundShown(true));
    assert_eq!(app.background_load.as_ref().map(|load| load.blur), Some(9));
    std::fs::remove_dir_all(&dir).ok();
}
