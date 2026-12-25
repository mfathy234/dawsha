use dawsha_desktop::settings::{parse, to_json, Settings, Theme};

#[test]
fn legacy_theme_values_migrate_and_unknown_values_use_default() {
    assert_eq!(parse(r#"{"theme":"Dark"}"#).0.theme, Theme::GridDark);
    assert_eq!(parse(r#"{"theme":"Light"}"#).0.theme, Theme::DawshaDaylight);
    assert_eq!(parse(r#"{"theme":"retired"}"#).0.theme, Theme::GridDark);
    for theme in Theme::ALL {
        let settings = Settings {
            theme,
            ..Settings::default()
        };
        assert_eq!(parse(&to_json(&settings)).0, settings, "{}", theme.id());
    }
}

fn luminance(color: iced::Color) -> f32 {
    let channel = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Text reads on every surface of the comfortable themes, and none of them has a white area.
#[test]
fn the_tinted_themes_are_readable_and_not_white() {
    use dawsha_desktop::{settings::Accent, theme::palette};
    for theme in [
        Theme::SlatePaper,
        Theme::Carbon,
        Theme::Linden,
        Theme::Fog,
        Theme::Stone,
        Theme::Rain,
    ] {
        let p = palette(theme, Accent::Emerald);
        for ground in [p.bg, p.chrome, p.surface, p.raised, p.pop, p.well] {
            let light = luminance(ground);
            assert_eq!(light > 0.3, theme.is_light(), "{}", theme.id());
            assert!(light < 0.85, "{} has a white area", theme.id());
            for ink in [p.text, p.text2] {
                let ink = luminance(ink);
                let ratio = (light.max(ink) + 0.05) / (light.min(ink) + 0.05);
                assert!(ratio >= 4.5, "{}: {ratio}", theme.id());
            }
        }
    }
}
