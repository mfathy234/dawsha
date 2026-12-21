//! Live font selection tests cover defaults, replacement and the interned iced family names.

use dawsha_desktop::ui::fonts::{self, FontChoice};

#[test]
fn choices_default_change_and_reset_and_names_are_interned() {
    fonts::set_choice(FontChoice::default());
    assert_eq!(fonts::ui().family, iced::font::Family::Name("Geist"));
    assert_eq!(
        fonts::mono().family,
        iced::font::Family::Name("JetBrains Mono")
    );
    assert_eq!(fonts::terminal().family, iced::Font::MONOSPACE.family);
    assert_eq!(
        fonts::arabic().family,
        iced::font::Family::Name("Dawsha Arabic")
    );

    let first = fonts::intern("Arabic Typeface");
    let second = fonts::intern("Arabic Typeface");
    assert!(std::ptr::eq(first, second));

    fonts::set_choice(FontChoice {
        ui: Some("Inter".into()),
        code: Some("Cascadia Mono".into()),
        arabic: Some("Cairo".into()),
    });
    assert_eq!(fonts::ui().family, iced::font::Family::Name("Inter"));
    assert_eq!(
        fonts::mono().family,
        iced::font::Family::Name("Cascadia Mono")
    );
    assert_eq!(
        fonts::terminal().family,
        iced::font::Family::Name("Cascadia Mono")
    );
    assert_eq!(fonts::arabic().family, iced::font::Family::Name("Cairo"));
    fonts::set_choice(FontChoice::default());
}
