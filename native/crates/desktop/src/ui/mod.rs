//! Dawsha's design system for the native window: the tokens, typefaces, icons and components
//! every screen is built from. Screens use these instead of styling iced widgets themselves,
//! so the whole app follows one design and a change here reaches every screen.
//! The spec is `docs/native/design-system.md`.

pub mod account_pill;
pub mod ambient;
pub mod backdrop;
pub mod badge;
pub mod bar;
pub mod beat;
pub mod blocks;
pub mod board;
pub mod board_bar;
pub mod board_meta;
pub mod board_tabs;
mod bubble;
pub mod button;
pub mod caption;
pub mod card;
pub mod chart;
pub mod chat_rows;
mod chat_table;
pub mod chat_text;
pub mod chip;
pub mod code_editor;
pub mod code_layout;
pub mod code_view;
pub mod columns;
mod composer;
pub mod context_area;
pub mod dash;
mod dash_anchor;
mod dash_data;
pub mod day_lane;
pub mod desk;
pub mod diagram_kit;
pub mod dialog;
pub mod diff;
pub mod doc_tabs;
pub mod drag;
pub mod dropdown;
pub mod enter;
pub mod factory;
pub mod family_card;
pub mod field;
pub mod file_mark;
pub mod file_row;
pub mod files_icons;
pub mod fills;
pub mod fit_row;
pub mod focus;
pub mod focus_nav;
pub mod fold;
pub mod fonts;
pub mod frame;
pub mod frame_icons;
mod frame_limit;
pub mod glide;
pub mod glyph_fonts;
pub mod grid;
mod grid_scroll;
pub mod gutter;
mod height_grip;
pub mod highlight;
pub mod hover;
pub mod http_buttons;
pub mod http_field;
pub mod http_kit;
mod hung_menu;
pub mod icons;
pub mod ime;
pub mod inventory;
pub mod island;
pub mod island_ring;
pub mod key_card;
pub mod keyed_rows;
pub mod layout;
pub mod list;
pub mod live;
pub mod look;
pub mod look_offer;
pub mod markdown;
pub mod marks;
pub mod markup;
pub mod menu;
mod meter;
pub mod mission;
pub mod mockup;
pub mod motion;
mod moves;
pub mod nav;
mod note_kit;
pub mod note_list;
pub mod notice;
pub mod orch;
pub mod overlay;
pub mod page_menu;
pub mod palette;
pub mod pane;
pub mod pane_split;
pub mod paper;
mod pending;
pub mod picker;
pub mod pieces;
pub mod pip;
mod pip_antigravity;
mod pip_cat;
mod pip_cat_wear;
mod pip_claude;
mod pip_codex;
mod pip_dot;
mod pip_fen;
pub mod pip_fx;
mod pip_mar3y;
mod pip_mar3y_treats;
mod pip_mien;
mod pip_nilo;
pub mod pip_pair;
mod pip_person;
mod pip_pim;
pub(crate) mod pip_pixel;
mod pip_seat;
mod pip_toy;
pub mod pip_wear;
pub mod placed;
pub mod plate;
pub mod popover;
pub mod press;
pub mod project_icon;
pub mod qr_code;
pub mod resize_grip;
pub mod reveal;
mod steady;
pub use steady::steady;
pub mod review;
pub mod review_page;
pub mod rings;
pub mod rows_window;
pub mod seek;
pub mod segmented;
pub mod select;
pub mod select_area;
mod select_find;
mod select_hit;
pub mod select_text;
pub mod sessions;
pub mod shade;
pub mod shift;
pub mod slide;
pub mod slide_in;
pub mod slider;
pub mod spinner;
pub mod splitter;
pub mod spotlight;
pub mod sql;
pub mod sql_highlight;
mod stacked;
pub mod start_kit;
pub mod states;
mod surface;
pub mod svg_path;
pub mod switch;
pub mod table;
pub mod tabs;
pub mod tags;
pub mod term_parts;
pub mod theme_card;
pub mod thread_keep;
pub mod thread_window;
pub mod tokens;
pub mod tree;
pub mod typo;
pub mod watch;
pub mod well;
pub mod wipe;
pub mod wizard;
pub mod zoomed;

pub use account_pill::{account_disc, account_pill};
pub use backdrop::{backdrop, preview as picture_preview};
pub use bar::{bar, charge, BarSize, Level};
pub use blocks::{
    account_drag_handle, account_drop_target, account_tint, color_dot, inset, reply_card, ringed,
    span, swatch, tint_row, InsetFill,
};
pub use board::{
    board_detail, board_face, board_item, board_row, board_skeleton, focus_ring, BoardItem,
    BoardRow, SideTone, BOARD_ROW,
};
pub use board_bar::{
    board_clear, board_notice, board_pill, board_search, board_segments, board_separator,
    fold_head, Pill, Segment, PILL_HEIGHT, SEARCH_HEIGHT,
};
pub use board_meta::{MetaPart, WorkMark};
pub use board_tabs::{board_tabs, flat_choices, BOARD_HEAD};
pub use bubble::bubble;
pub use button::{
    block_row, btn, content_button, detail_select, icon_btn, icon_btn_above, icon_btn_badged,
    icon_btn_menu, icon_btn_unread, icon_toggle, run_button, run_config_picker, split,
    split_with_icon, tip_beside, tip_on, wide_button, Btn, IconSize, Kind, Size,
};
pub use card::{
    anchor, card, card_button, card_headed, card_raised, card_rows, filled, floating_card, region,
    seam, seam_v, slab, speech, tile, Tile,
};
pub use chart::{chart, Chart};
pub use chip::{avatar, chip, counter, mark, method_chip, tinted, ChipSize, Tone};
pub use code_view::file_lines as code_file_lines;
pub use columns::{stacked, Stack};
pub use composer::composer;
pub use context_area::context_area;
pub use dialog::{
    confirm, confirm_label, confirm_many, dialog_card, dialog_card_dense, dialog_frame,
    dialog_layer, dialog_layer_closing, modal, modal_top, shorten, Verb,
};
pub use dropdown::{dropdown, dropdown_panel};
pub use field::{
    area_style as field_area_style, check, check_maybe, code_editor, code_editor_with_id,
    code_editor_with_placeholder, field, message_box, note_box, text_box, text_box_hinted, toggle,
    toggle_maybe,
};
pub use file_mark::{file_mark, folder_mark, MARK_WIDTH};
pub use file_row::{file_row, found_row, shorten_folder, FileRow, FoundRow, FOUND_H};
pub use frame_limit::{asleep, frame_limit, Pace};
pub use height_grip::height_grip;
pub use highlight::{found_text, hit_row};
pub use hover::{hover_actions, hover_area};
pub use hung_menu::hung_menu;
pub use layout::scroll_named;
pub use layout::{
    hero_header, inline_views, logo, logo_button, named_scroll, named_scroll_fit, page, page_fixed,
    page_head, page_header, page_scroll, scroll, scroll_bare, scroll_fit, scroll_fit_named,
    scroll_sized, scroll_talk, scroll_watched, section, settings_scroll, side_panel, sidebar,
    top_bar, view_switch, View, SIDE_SCROLL,
};
pub use list::{
    card_row, data_cell, data_cell_aligned, fit_line, fold_header, group_header, head_cell,
    led_row, list_row, menu_tab, option_row, panel, pref_group, pref_row, pref_stack, row_mark,
    setting_row, setting_row_flush, sort_head, sticky_table, table_frame, tall_row, Lead,
};
pub use look::{Ink, Look};
pub use markdown::{
    image_full_handle, image_in_thread, image_preview, image_preview_sized, image_thumbnail,
    image_thumbnail_handle, linked_text, markdown_table, markdown_text, svg_preview,
};
pub use marks::{agent_color, highlighted};
pub use menu::{
    float, leaving_toast, menu, menu_danger, menu_group, menu_item, menu_item_at, menu_press,
    menu_row, menu_separator, popup_centered, popup_layer, press_row, press_row_calm,
    press_row_lit, toast, Anchor,
};
pub use meter::{meter, sheet};
pub use moves::on_moves;
pub use note_kit::{
    body_box, card as note_card, check as round_check, chip as link_chip, item as note_item,
    menu_row as note_menu_row, opens, pill as note_pill, rule, sheet as note_sheet, sheet_body,
    sheet_title, sheet_words, struck, title as note_heading, title_box, CHECK as NOTE_LEAD,
    TITLE_ID as NOTE_TITLE,
};
pub use notice::notice;
pub use pane::{pane_frame, pane_header, pane_title, state_mark};
pub use pane_split::split_grid;
pub use pending::{card_failed, card_loading, skeleton, Shape};
pub use picker::{compact_picker, picker, select_field, Choice};
pub use pieces::{
    band, choice, flag, flat_card, framed, list_button, marked, mono_block, pill, surface_card,
    well_card, ChoiceStyle, Tint,
};
pub use pip_seat::{notice_clear, notice_mark, seat_clear, seat_give_way, seat_mark, seat_take};
pub use popover::{anchored, anchored_start};
pub use project_icon::{project_face, ProjectFace};
pub use review::{
    diff_line, diff_pair, diff_side, draft_box, surface_band, thread_card, Code, Comment, DiffMark,
    Half,
};
pub use review_page::{merge_line, review_file_row, review_skeleton, review_title};
pub use seek::{seek, seek_element, seek_markers, SeekMarker};
pub use segmented::{segment, segment_maybe, segmented, SegStyle, Segment as SegItem};
pub use select::{chooser, menu as select_menu, select as select_button};
pub use slider::slider;
pub use splitter::{splitter, SeamEdge, SplitAxis};
pub use stacked::{legend as stacked_legend, stacked_chart, StackBar};
pub use states::{
    callout, callout_stacked, empty, empty_line, empty_page, error_block, error_block_flush,
    error_detail, error_line, loading, Severity,
};
pub use table::{line_band, link, state_word, sunk, table_row, well};
pub use tabs::{file_tabs, panel_tabs, pill_tabs, tab, tab_maybe, tabs, tabs_fill, PanelTabItem};
pub use term_parts::{
    term_card, term_cover, term_flash, term_images, term_mark, term_pop, term_strip, ImagePiece,
};
pub use typo::{
    clamp_lines, fill_line, fit_text, fit_width, isolate, joined, line, ltr, plain, sample, t, tc,
    text_width, Role,
};
pub use watch::{on_escape, on_escape_maybe, on_release_anywhere};
pub use well::{area, json_area, Ground};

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

/// A 16 px icon with a small accent dot at its corner while what it marks is new.
pub fn marked_icon<'a, M: 'a>(
    look: &Look,
    icon: icons::Icon,
    ink: Ink,
    new: bool,
) -> Element<'a, M> {
    let mark = icon_ink(look, icon, tokens::ICON_MD, ink);
    if !new {
        return mark;
    }
    let color = look.ink(Ink::Accent);
    let dot = iced::widget::container(iced::widget::Space::new())
        .width(iced::Length::Fixed(7.0))
        .height(iced::Length::Fixed(7.0))
        .style(move |_| iced::widget::container::Style {
            background: Some(color.into()),
            border: iced::border::rounded(3.5),
            ..iced::widget::container::Style::default()
        });
    let corner = iced::widget::container(dot)
        .width(iced::Length::Fill)
        .align_x(iced::alignment::Horizontal::Right);
    iced::widget::stack![
        iced::widget::container(mark).padding(iced::Padding::from([2.0, 3.0])),
        corner
    ]
    .width(iced::Length::Fixed(tokens::ICON_MD + 6.0))
    .into()
}

/// An icon in an ink colour of the theme.
pub fn icon_ink<'a, M: 'a>(look: &Look, icon: icons::Icon, size: f32, ink: Ink) -> Element<'a, M> {
    icon_sized(icon, size, look.ink(ink))
}
