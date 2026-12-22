//! Terminal family selection preserves bold and italic terminal cell styling.

use dawsha_desktop::ui::fonts::{named_font, with_family};
use iced::font::{Family, Style, Weight};
use iced::Font;

#[test]
fn terminal_family_changes_keep_bold_italic_and_plain_cell_styles() {
    let terminal = named_font("Dawsha terminal test");
    for (weight, style) in [
        (Weight::Bold, Style::Italic),
        (Weight::Bold, Style::Normal),
        (Weight::Normal, Style::Italic),
        (Weight::Normal, Style::Normal),
    ] {
        let styled = Font {
            family: Family::Name("Editor test"),
            weight,
            style,
            ..Font::default()
        };
        let replaced = with_family(styled, terminal);
        assert_eq!(replaced.family, terminal.family);
        assert_eq!(replaced.weight, weight);
        assert_eq!(replaced.style, style);
    }
}
