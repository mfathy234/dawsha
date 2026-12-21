use dawsha_core::style::{Color as Term, Look};
use dawsha_desktop::paint::paint;
use dawsha_desktop::settings::{parse, to_json, Accent, Settings, Theme};
use dawsha_desktop::theme::palette;
use iced::Color;

fn luminance(color: Color) -> f32 {
    let channel = |value: f32| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (high, low) = if luminance(a) >= luminance(b) {
        (a, b)
    } else {
        (b, a)
    };
    (luminance(high) + 0.05) / (luminance(low) + 0.05)
}

#[test]
fn all_theme_ids_round_trip_through_settings() {
    for theme in Theme::ALL {
        let settings = Settings {
            theme,
            ..Settings::default()
        };
        assert_eq!(parse(&to_json(&settings)).0, settings, "{}", theme.id());
    }
}

#[test]
fn legacy_theme_values_migrate_and_unknown_values_use_default() {
    assert_eq!(parse(r#"{"theme":"Dark"}"#).0.theme, Theme::GridDark);
    assert_eq!(parse(r#"{"theme":"Light"}"#).0.theme, Theme::DawshaDaylight);
    assert_eq!(parse(r#"{"theme":"retired"}"#).0.theme, Theme::GridDark);
}

#[test]
fn terminal_palette_matches_electron_samples() {
    // The Electron app replaces the default dark theme's terminal colours at run time; these are the ones it shows.
    let dark = palette(Theme::GridDark, Accent::Emerald).terminal;
    assert_eq!(dark.background, Color::from_rgb8(0x0f, 0x11, 0x15));
    assert_eq!(dark.foreground, Color::from_rgb8(0xd9, 0xde, 0xe8));
    assert_eq!(dark.red, Color::from_rgb8(0xff, 0x8f, 0x8f));
    assert_eq!(dark.bright_white, Color::from_rgb8(0xf3, 0xf4, 0xf6));
    let light = palette(Theme::DawshaDaylight, Accent::Emerald).terminal;
    assert_eq!(light.background, Color::from_rgb8(0xf1, 0xf4, 0xf8));
    assert_eq!(light.green, Color::from_rgb8(0x0a, 0x6a, 0x40));
}

#[test]
fn text_contrast_is_readable_on_canvas_and_surface_for_every_theme() {
    for theme in Theme::ALL {
        let p = palette(theme, Accent::Emerald);
        assert!(contrast(p.text, p.bg) >= 4.5, "{} on bg", theme.id());
        assert!(
            contrast(p.text, p.surface) >= 4.5,
            "{} on surface",
            theme.id()
        );
    }
}

#[test]
fn ember_changes_ui_and_terminal_accent_without_changing_theme() {
    let mint = palette(Theme::Paper, Accent::Emerald);
    let ember = palette(Theme::Paper, Accent::Ember);
    assert_ne!(mint.accent, ember.accent);
    assert_ne!(mint.terminal.cursor, ember.terminal.cursor);
    let settings = Settings {
        theme: Theme::Nord,
        accent: Accent::Ember,
        ..Settings::default()
    };
    assert_eq!(parse(&to_json(&settings)).0, settings);
    let painted = paint(
        Look {
            fg: Term::Indexed(1),
            bg: Term::Default,
            flags: 0,
        },
        &ember,
        false,
    );
    assert_eq!(painted.fg, ember.terminal.red);
}
