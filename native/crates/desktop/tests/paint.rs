use dawsha_core::style::{Color as Term, Look, BOLD, INVERSE};
use dawsha_desktop::paint::paint;
use dawsha_desktop::settings::{Accent, Theme};
use dawsha_desktop::theme::palette;
use iced::Color;

#[test]
fn default_colours_come_from_the_theme() {
    let p = palette(Theme::Dark, Accent::Emerald);
    let out = paint(Look::default(), &p, true);
    assert_eq!(out.fg, p.term_fg);
    assert_eq!(out.bg, None);
}

#[test]
fn palette_indexes_follow_the_theme_and_the_xterm_table() {
    let p = palette(Theme::Light, Accent::Emerald);
    let red = Look {
        fg: Term::Indexed(1),
        ..Look::default()
    };
    assert_eq!(paint(red, &p, false).fg, p.terminal.red);
    let orange = Look {
        fg: Term::Indexed(208),
        ..Look::default()
    };
    assert_eq!(paint(orange, &p, false).fg, Color::from_rgb8(255, 135, 0));
    let exact = Look {
        bg: Term::Rgb(1, 2, 3),
        ..Look::default()
    };
    assert_eq!(paint(exact, &p, false).bg, Some(Color::from_rgb8(1, 2, 3)));
}

#[test]
fn inverse_swaps_colours_even_when_they_are_defaults() {
    let p = palette(Theme::Dark, Accent::Emerald);
    let out = paint(
        Look {
            flags: INVERSE,
            ..Look::default()
        },
        &p,
        true,
    );
    assert_eq!(out.fg, p.well);
    assert_eq!(out.bg, Some(p.term_fg));
}

#[test]
fn bold_uses_a_bold_monospace_font() {
    let p = palette(Theme::Dark, Accent::Emerald);
    let out = paint(
        Look {
            flags: BOLD,
            ..Look::default()
        },
        &p,
        true,
    );
    assert_eq!(out.font.weight, iced::font::Weight::Bold);
    assert_eq!(out.font.family, iced::Font::MONOSPACE.family);
}
