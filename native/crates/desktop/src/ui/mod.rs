//! Dawsha's design system for the native window: the tokens, typefaces, icons and components
//! every screen is built from. Screens use these instead of styling iced widgets themselves,
//! so the whole app follows one design and a change here reaches every screen.
//! The spec is `docs/native/design-system.md`.

pub mod backdrop;
pub mod bar;
pub mod blocks;
pub mod button;
pub mod card;
pub mod chip;
pub mod code_layout;
pub mod code_view;
pub mod context_area;
pub mod dialog;
pub mod doc_tabs;
pub mod enter;
pub mod field;
pub mod file_mark;
pub mod file_row;
pub mod files_icons;
pub mod fonts;
pub mod frame;
pub mod frame_icons;
pub mod grid;
mod grid_scroll;
mod height_grip;
pub mod icons;
pub mod layout;
pub mod list;
pub mod look;
pub mod markdown;
pub mod menu;
pub mod motion;
pub mod nav;
pub mod overlay;
pub mod palette;
pub mod pane;
pub mod pip;
pub mod popover;
pub mod press;
pub mod rings;
pub mod seek;
pub mod segmented;
pub mod select;
pub mod slide;
pub mod slider;
pub mod spinner;
pub mod splitter;
pub mod sql;
pub mod sql_highlight;
pub mod states;
mod surface;
pub mod svg_path;
pub mod switch;
pub mod tabs;
pub mod theme_card;
pub mod tokens;
pub mod tree;
pub mod typo;
pub mod watch;

pub use backdrop::{backdrop, preview as picture_preview};
pub use bar::{bar, charge, BarSize, Level};
pub use blocks::{
    account_drag_handle, account_drop_target, account_tint, inset, reply_card, span, swatch,
    tint_row, InsetFill,
};
pub use button::{
    btn, content_button, icon_btn, icon_btn_badged, run_button, run_config_picker, split,
    split_with_icon, tip_on, IconSize, Kind, Size,
};
pub use card::{anchor, card, card_button, card_headed, region, seam, seam_v, speech, tile, Tile};
pub use chip::{chip, counter, mark, tinted, ChipSize, Tone};
pub use code_view::{editor as code_editor_view, file_lines as code_file_lines};
pub use context_area::context_area;
pub use dialog::{confirm, confirm_many, dialog_card, dialog_frame, dialog_layer, modal, Verb};
pub use field::{check, check_maybe, code_editor, field, toggle, toggle_maybe};
pub use file_mark::{file_mark, folder_mark};
pub use file_row::{file_row, FileRow};
pub use height_grip::height_grip;
pub use layout::{
    hero_header, inline_views, logo, logo_button, page, page_fixed, page_header, page_scroll,
    scroll, scroll_fit, scroll_watched, section, side_panel, sidebar, top_bar, view_switch, View,
};
pub use list::{
    data_cell, data_cell_aligned, fit_line, group_header, head_cell, list_row, panel, setting_row,
    sticky_table, table_frame, Lead,
};
pub use look::{Ink, Look};
pub use markdown::{
    image_full_handle, image_in_thread, image_preview, image_thumbnail, image_thumbnail_handle,
    linked_text, markdown_table, markdown_text, svg_preview,
};
pub use menu::{menu, menu_group, menu_item, menu_row, menu_separator, popup_layer, toast, Anchor};
pub use pane::{pane_frame, pane_header, pane_title, state_mark};
pub use popover::anchored;
pub use seek::{seek, seek_element, seek_markers, SeekMarker};
pub use segmented::{segment, segment_maybe, segmented, SegStyle};
pub use select::{menu as select_menu, select as select_button};
pub use slider::slider;
pub use splitter::{splitter, SeamEdge, SplitAxis};
pub use states::{
    callout, empty, empty_line, empty_page, error_block, error_block_flush, loading, skeleton,
    Severity,
};
pub use tabs::{panel_tabs, tab, tab_maybe, tabs, tabs_fill, PanelTabItem};
pub use typo::{fit_text, fit_width, line, sample, t, tc, text_width, Role};
pub use watch::{on_escape, on_release_anywhere};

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
