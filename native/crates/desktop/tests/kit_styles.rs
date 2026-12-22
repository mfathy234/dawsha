//! The edges each shared component draws, per state, as Electron 1.16.5 has them.

use dawsha_desktop::settings::{Accent, Theme};
use dawsha_desktop::theme::palette;
use dawsha_desktop::ui::{
    self, button, card, chip, field, list, menu, segmented, select, states, tokens,
};
use dawsha_desktop::ui::{Kind, Look, SegStyle, Severity, Tone};
use iced::widget::button::Status;
use iced::widget::text_input;

const STATES: [Status; 4] = [
    Status::Active,
    Status::Hovered,
    Status::Pressed,
    Status::Disabled,
];

fn look(theme: Theme) -> Look {
    Look::new(palette(theme, Accent::Emerald))
}

fn themes() -> [Look; 3] {
    [
        look(Theme::GridDark),
        look(Theme::DawshaDaylight),
        look(Theme::DawshaCards),
    ]
}

fn close(a: iced::Color, b: iced::Color) -> bool {
    [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
        .iter()
        .all(|(x, y)| (x - y).abs() < 0.004)
}

#[test]
fn lines_come_from_the_theme_border_as_theme_manager_sets_them() {
    let dark = look(Theme::GridDark);
    let border = iced::Color::from_rgb8(0x34, 0x3b, 0x48);
    assert!(close(dark.line, iced::Color { a: 0.82, ..border }));
    assert!(close(dark.line_strong, border));
    let light = look(Theme::DawshaDaylight);
    let border = iced::Color::from_rgb8(0xae, 0xb8, 0xc5);
    assert!(close(light.line, iced::Color { a: 0.75, ..border }));
    assert!(close(light.line_strong, border));
}

#[test]
fn rings_and_seams_are_the_stylesheets_own() {
    let dark = look(Theme::GridDark);
    assert!(close(
        dark.ring,
        iced::Color::from_rgba8(255, 255, 255, 0.06)
    ));
    let light = look(Theme::DawshaDaylight);
    assert!(close(light.ring, iced::Color::from_rgba8(24, 28, 40, 0.10)));
}

#[test]
fn only_secondary_and_anchor_buttons_have_an_outline() {
    for look in themes() {
        for status in STATES {
            for kind in [Kind::Default, Kind::OnAnchor] {
                let style = button::button_style(&look, kind, status);
                assert_eq!(style.border.width, 1.0, "{kind:?} {status:?}");
            }
            for kind in [
                Kind::Primary,
                Kind::Danger,
                Kind::DangerQuiet,
                Kind::Ghost,
                Kind::Inverse,
            ] {
                let style = button::button_style(&look, kind, status);
                assert_eq!(style.border.width, 0.0, "{kind:?} {status:?}");
            }
        }
    }
}

#[test]
fn a_hovered_secondary_button_keeps_the_quiet_line() {
    let look = look(Theme::GridDark);
    let style = button::button_style(&look, Kind::Default, Status::Hovered);
    assert!(close(style.border.color, look.line));
}

#[test]
fn a_quiet_destructive_action_is_a_round_cornered_link() {
    let look = look(Theme::GridDark);
    let style = button::button_style(&look, Kind::DangerQuiet, Status::Hovered);
    assert_eq!(style.border.radius.top_left, tokens::R_CONTROL);
}

#[test]
fn icon_buttons_and_chips_have_no_outline() {
    for look in themes() {
        for on in [false, true] {
            for status in STATES {
                assert_eq!(button::icon_style(&look, on, status).border.width, 0.0);
            }
        }
        for tone in [Tone::Neutral, Tone::Muted, Tone::Accent, Tone::Needs] {
            assert_eq!(chip::chip_style(&look, tone).border.width, 0.0);
        }
    }
}

#[test]
fn a_quiet_segmented_control_has_no_track_outline() {
    for look in themes() {
        let quiet = segmented::track_style(&look, SegStyle::Quiet);
        assert_eq!(quiet.border.width, 0.0);
        assert_eq!(
            segmented::track_style(&look, SegStyle::Accent).border.width,
            1.0
        );
        for style in [SegStyle::Quiet, SegStyle::Accent] {
            for selected in [false, true] {
                for status in STATES {
                    let seg = segmented::segment_style(&look, style, selected, status);
                    assert_eq!(seg.border.width, 0.0);
                }
            }
        }
    }
}

#[test]
fn a_selected_row_is_a_fill_and_only_the_raised_one_has_a_ring() {
    for look in themes() {
        for status in STATES {
            assert_eq!(
                list::row_style(&look, true, false, status).border.width,
                0.0
            );
            assert_eq!(
                list::row_style(&look, false, false, status).border.width,
                0.0
            );
            let raised = list::row_style(&look, true, true, status);
            assert_eq!(raised.border.width, 1.0);
            assert!(close(raised.border.color, look.ring));
        }
        for checked in [false, true] {
            for status in STATES {
                assert_eq!(menu::item_style(&look, checked, status).border.width, 0.0);
            }
        }
    }
}

#[test]
fn a_dialog_is_pop_coloured_with_a_14_pixel_corner() {
    for look in themes() {
        let dialog = card::dialog_style(&look);
        assert_eq!(dialog.border.radius.top_left, tokens::R_POP);
        assert_eq!(dialog.border.width, 1.0);
        assert_eq!(dialog.background, Some(look.p.pop.into()));
    }
}

#[test]
fn an_error_toast_keeps_the_quiet_edge() {
    for look in themes() {
        let toast = menu::toast_style(&look);
        assert_eq!(toast.border.width, 1.0);
        assert_eq!(toast.border.color, look.line);
        assert_eq!(toast.border.radius.top_left, tokens::R_CARD);
    }
}

#[test]
fn a_callout_is_a_fill_without_an_outline() {
    for look in themes() {
        for severity in [Severity::Info, Severity::Warning, Severity::Error] {
            assert_eq!(states::callout_style(&look, severity).border.width, 0.0);
        }
    }
}

#[test]
fn fields_keep_their_edge_and_a_thicker_focus_ring() {
    for look in themes() {
        let rest = field::input_style(&look, text_input::Status::Active, false, false);
        assert_eq!(rest.border.width, 1.0);
        assert_eq!(rest.border.color, look.field_ring);
        let focused = field::input_style(
            &look,
            text_input::Status::Focused { is_hovered: false },
            false,
            false,
        );
        assert_eq!(focused.border.width, 2.0);
        assert_eq!(focused.border.color, look.focus);
    }
}

#[test]
fn the_logo_has_the_same_colours_in_every_theme() {
    let svg = ui::layout::logo_svg();
    for colour in ["#0c0e12", "#34d399", "#06281c"] {
        assert!(svg.contains(colour), "{colour}");
    }
}

#[test]
fn a_picker_is_a_square_cornered_well_with_the_field_edge() {
    for look in themes() {
        let style = select::trigger_style(&look, Status::Active);
        assert_eq!(style.border.radius.top_left, tokens::R_CONTROL);
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.background, Some(look.p.well.into()));
    }
}
