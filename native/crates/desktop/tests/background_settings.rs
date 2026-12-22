//! The background picture's saved shape: the picture path, whether it shows, and its dim.

use dawsha_desktop::settings::{self, BackgroundImage, Settings};

#[test]
fn the_default_has_no_picture_and_the_electron_dim() {
    assert_eq!(
        Settings::default().background_image,
        BackgroundImage {
            enabled: false,
            path: None,
            dim: 70,
            blur: 0,
        }
    );
}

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

#[test]
fn a_picture_without_a_path_is_never_shown() {
    let (settings, _) =
        settings::parse(r#"{"backgroundImage":{"enabled":true,"path":null,"dim":30}}"#);
    assert!(!settings.background_image.enabled);
    assert_eq!(settings.background_image.path, None);
    let (blank, _) =
        settings::parse(r#"{"backgroundImage":{"enabled":true,"path":"   ","dim":30}}"#);
    assert!(!blank.background_image.enabled);
}

#[test]
fn a_dim_out_of_range_is_clamped_and_a_bad_dim_is_reported() {
    let (high, warnings) =
        settings::parse(r#"{"backgroundImage":{"enabled":true,"path":"C:\\a.png","dim":200}}"#);
    assert_eq!(high.background_image.dim, 90);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (bad, warnings) =
        settings::parse(r#"{"backgroundImage":{"enabled":true,"path":"C:\\a.png","dim":"half"}}"#);
    assert_eq!(bad.background_image.dim, 70);
    assert!(warnings.iter().any(|w| w.contains("dim")), "{warnings:?}");
}

#[test]
fn a_picture_entry_that_is_not_an_object_is_reported() {
    let (settings, warnings) = settings::parse(r#"{"backgroundImage":"wall.png"}"#);
    assert_eq!(settings.background_image, BackgroundImage::default());
    assert!(
        warnings.iter().any(|w| w.contains("backgroundImage")),
        "{warnings:?}"
    );
}

#[test]
fn a_dim_the_person_chose_is_kept_even_below_the_default() {
    let (settings, warnings) =
        settings::parse(r#"{"backgroundImage":{"enabled":true,"path":"C:\\a.png","dim":40}}"#);
    assert_eq!(settings.background_image.dim, 40);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_blur_is_saved_next_to_the_dim_and_clamped_to_twenty() {
    let settings = Settings {
        background_image: BackgroundImage {
            enabled: true,
            path: Some("C:\\Pictures\\wall.png".into()),
            dim: 70,
            blur: 12,
        },
        ..Settings::default()
    };
    let text = settings::to_json(&settings);
    assert!(text.contains("\"blur\": 12"), "{text}");
    let (back, warnings) = settings::parse(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.background_image.blur, 12);
    let (high, _) = settings::parse(
        r#"{"backgroundImage":{"enabled":true,"path":"C:\\a.png","dim":70,"blur":50}}"#,
    );
    assert_eq!(high.background_image.blur, 20);
    assert_eq!(Settings::default().background_image.blur, 0);
}
