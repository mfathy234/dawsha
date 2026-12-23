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
