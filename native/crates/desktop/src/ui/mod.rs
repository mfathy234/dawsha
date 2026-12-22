//! Dawsha's design system for the native window: the tokens, typefaces, icons and components
//! every screen is built from. Screens use these instead of styling iced widgets themselves,
//! so the whole app follows one design and a change here reaches every screen.
//! The spec is `docs/native/design-system.md`.

pub mod bar;
pub mod blocks;
pub mod board;
pub mod button;
pub mod card;
pub mod chip;
pub mod code_view;
pub mod dialog;
pub mod enter;
pub mod field;
pub mod fonts;
pub mod icons;
pub mod layout;
pub mod list;
pub mod look;
pub mod markdown;
pub mod menu;
pub mod motion;
pub mod pane;
pub mod picker;
pub mod pip;
pub mod press;
pub mod review;
pub mod review_page;
pub mod segmented;
pub mod select;
pub mod slide;
pub mod spinner;
pub mod states;
pub mod svg_path;
pub mod switch;
pub mod tabs;
pub mod theme_card;
pub mod tokens;
pub mod typo;

pub use bar::{bar, BarSize, Level};
pub use blocks::{span, swatch};
pub use board::{
    board_detail, board_row, board_skeleton, board_tabs, flat_choices, fold_head, BoardRow,
    BOARD_HEAD,
};
pub use button::{btn, icon_btn, split, tip_on, IconSize, Kind, Size};
pub use card::{anchor, card, card_button, card_headed, region, seam, seam_v, speech, tile, Tile};
pub use chip::{avatar, chip, counter, mark, tinted, ChipSize, Tone};
pub use code_view::{editor as code_editor_view, file_lines as code_file_lines};
pub use dialog::{confirm, confirm_many, dialog_card, dialog_frame, dialog_layer, modal, Verb};
pub use field::{check, check_maybe, code_editor, field, toggle};
pub use layout::scroll_named;
pub use layout::{
    hero_header, inline_views, logo, logo_button, page, page_fixed, page_header, page_scroll,
    scroll, section, side_panel, sidebar, top_bar, view_switch, View,
};
pub use list::{
    data_cell, group_header, head_cell, list_row, panel, setting_row, table_frame, Lead,
};
pub use look::{Ink, Look};
pub use markdown::{image_preview, markdown_table, markdown_text, svg_preview};
pub use menu::{menu, menu_group, menu_item, menu_separator, popup_layer, toast, Anchor};
pub use pane::{pane_frame, pane_header, pane_title};
pub use picker::{picker, Choice};
pub use review::{
    diff_line, diff_pair, diff_side, draft_box, surface_band, thread_card, Code, Comment, DiffMark,
    Half,
};
pub use review_page::{file_row, merge_line, review_skeleton, review_title};
pub use segmented::{segment, segmented, SegStyle};
pub use select::{menu as select_menu, select as select_button};
pub use states::{
    callout, empty, empty_line, empty_page, error_block, loading, skeleton, Severity,
};
pub use tabs::{tab, tabs};
pub use typo::{fill_line, fit_text, fit_width, line, sample, t, tc, text_width, Role};

use iced::widget::svg;
use iced::{Color, Element, Length};

/// An icon at its default size, tinted with `color`.
pub fn icon<'a, M: 'a>(icon: icons::Icon, color: Color) -> Element<'a, M> {
    icon_sized(icon, f32::from(icon.size), color)
}

/// An icon at `size` pixels, tinted with `color`.
pub fn icon_sized<'a, M: 'a>(icon: icons::Icon, size: f32, color: Color) -> Element<'a, M> {
    svg(icon.handle())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

/// An icon in an ink colour of the theme.
pub fn icon_ink<'a, M: 'a>(look: &Look, icon: icons::Icon, size: f32, ink: Ink) -> Element<'a, M> {
    icon_sized(icon, size, look.ink(ink))
}
