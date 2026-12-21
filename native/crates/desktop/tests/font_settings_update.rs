//! Font update helpers preserve settings and immediately refresh the global font store.

use dawsha_desktop::app::{apply_font_choice, reset_font_choices};
use dawsha_desktop::settings::{self, Settings};
use dawsha_desktop::ui::fonts::{self, FontSlot};

#[test]
fn picking_font_updates_saved_settings_and_live_font() {
    let mut settings = Settings {
        font_size: 17.0,
        ..Settings::default()
    };
    apply_font_choice(&mut settings, FontSlot::Code, Some("Cascadia Mono".into()));
    assert_eq!(settings.code_font.as_deref(), Some("Cascadia Mono"));
    assert_eq!(
        fonts::terminal().family,
        iced::font::Family::Name("Cascadia Mono")
    );
    let saved = settings::to_json(&settings);
    assert!(saved.contains("\"codeFont\": \"Cascadia Mono\""));

    apply_font_choice(&mut settings, FontSlot::Arabic, Some("Cairo".into()));
    assert_eq!(fonts::arabic().family, iced::font::Family::Name("Cairo"));
    settings.font_size = 19.0;
    reset_font_choices(&mut settings);
    assert_eq!(settings.ui_font, None);
    assert_eq!(settings.code_font, None);
    assert_eq!(settings.arabic_font, None);
    assert_eq!(settings.font_size, 19.0);
    assert_eq!(fonts::ui().family, iced::font::Family::Name("Geist"));
    assert_eq!(fonts::terminal().family, iced::Font::MONOSPACE.family);
}
