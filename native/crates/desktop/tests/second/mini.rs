//! The Mini window's view model, its window settings and the settings it saves.

use dawsha_desktop::settings::{parse, to_json, MiniBounds, Settings};

#[test]
fn companion_and_mini_bounds_round_trip_through_settings() {
    let settings = Settings {
        companion: false,
        mini_bounds: Some(MiniBounds {
            x: 5.0,
            y: 6.0,
            width: 320.0,
            height: 400.0,
        }),
        ..Settings::default()
    };
    let (back, warnings) = parse(&to_json(&settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back, settings);
    assert!(Settings::default().companion);
    assert_eq!(Settings::default().mini_bounds, None);
}

#[test]
fn folding_shows_the_header_alone_and_keeps_the_height_to_return_to() {
    use dawsha_desktop::mini::{kept_height, shown_size, FOLDED_HEIGHT};
    let saved = iced::Size::new(360.0, 500.0);
    assert_eq!(
        shown_size(saved, true),
        iced::Size::new(360.0, FOLDED_HEIGHT)
    );
    assert_eq!(shown_size(saved, false), saved);
    assert_eq!(kept_height(500.0, FOLDED_HEIGHT, true), 500.0);
    // A late resize from the folded window does not replace it either.
    assert_eq!(kept_height(500.0, FOLDED_HEIGHT, false), 500.0);
    assert_eq!(kept_height(500.0, 420.0, false), 420.0);
}
