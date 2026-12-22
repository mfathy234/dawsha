//! Drawing frames never reads or decodes the background picture again: the decode happens once, when
//! the picture is chosen or restored, and every frame only draws the copy in memory. This test has
//! its own process so the decode counter is not shared with other tests.

use dawsha_desktop::app::{background, update, App, Msg};
use dawsha_desktop::background_image::{self, decodes_started};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::window;
use image::{Rgba, RgbaImage};

#[test]
fn drawing_frames_never_decodes_the_picture_again() {
    let dir = std::env::temp_dir().join(format!("dawsha-background-frames-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    let picture = dir.join("wall.png");
    RgbaImage::from_pixel(16, 9, Rgba([40, 90, 160, 255]))
        .save_with_format(&picture, image::ImageFormat::Png)
        .expect("a png file");

    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    let _ = update(
        &mut app,
        Msg::BackgroundPicked(Some(picture.display().to_string())),
    );
    let request = app
        .background_load
        .as_ref()
        .expect("a load is waiting")
        .request;
    let before = decodes_started();
    let _ = update(
        &mut app,
        Msg::BackgroundLoaded(request, background_image::load(&picture)),
    );
    assert_eq!(decodes_started(), before + 1);
    assert_eq!(background::shown_dim(&app), Some(70));

    for _ in 0..5 {
        let _ = view(&app, window::Id::unique());
    }
    assert_eq!(decodes_started(), before + 1);
    std::fs::remove_dir_all(&dir).ok();
}
