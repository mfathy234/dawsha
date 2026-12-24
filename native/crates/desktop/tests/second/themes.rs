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
