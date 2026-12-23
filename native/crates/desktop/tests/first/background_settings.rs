//! The background picture's saved shape: the picture path, whether it shows, and its dim.

use dawsha_desktop::settings::{self, BackgroundImage, Settings};

#[test]
fn a_saved_picture_round_trips() {
    let settings = Settings {
        background_image: BackgroundImage {
            enabled: true,
            path: Some("C:\\Pictures\\wall.png".into()),
            dim: 45,
            blur: 0,
        },
        ..Settings::default()
    };
    let text = settings::to_json(&settings);
    assert!(text.contains("\"backgroundImage\""));
    let (back, warnings) = settings::parse(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.background_image, settings.background_image);
}
