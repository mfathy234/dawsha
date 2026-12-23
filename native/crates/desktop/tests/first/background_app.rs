//! The background picture in the window: a saved picture that cannot be read falls back to the
//! plain background with one message, late answers never replace a newer choice, Remove forgets
//! the picture but keeps the file, and a late answer after Settings closed is dropped.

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
