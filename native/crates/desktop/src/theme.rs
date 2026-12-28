//! The Dawsha 1 theme tokens used by the native window and terminal panes.

use crate::settings::{Accent, Theme};
use iced::Color;

/// The terminal's background, cursor, selection and sixteen ANSI colours.
#[derive(Debug, Clone, Copy)]
pub struct TerminalPalette {
    /// Terminal ground.
    pub background: Color,
    /// Default terminal text.
    pub foreground: Color,
    /// Terminal cursor.
    pub cursor: Color,
    /// Text drawn over the cursor.
    pub cursor_accent: Color,
    /// Terminal selection fill.
    pub selection: Color,
    /// ANSI black.
    pub black: Color,
    /// ANSI red.
    pub red: Color,
    /// ANSI green.
    pub green: Color,
    /// ANSI yellow.
    pub yellow: Color,
    /// ANSI blue.
    pub blue: Color,
    /// ANSI magenta.
    pub magenta: Color,
    /// ANSI cyan.
    pub cyan: Color,
    /// ANSI white.
    pub white: Color,
    /// Bright ANSI black.
    pub bright_black: Color,
    /// Bright ANSI red.
    pub bright_red: Color,
    /// Bright ANSI green.
    pub bright_green: Color,
    /// Bright ANSI yellow.
    pub bright_yellow: Color,
    /// Bright ANSI blue.
    pub bright_blue: Color,
    /// Bright ANSI magenta.
    pub bright_magenta: Color,
    /// Bright ANSI cyan.
    pub bright_cyan: Color,
    /// Bright ANSI white.
    pub bright_white: Color,
}

/// Every color the window draws with, for one theme and accent.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Main window canvas.
    pub bg: Color,
    /// Top and navigation chrome.
    pub chrome: Color,
    /// Pane and card surface.
    pub surface: Color,
    /// Raised row surface.
    pub raised: Color,
    /// Popover surface.
    pub pop: Color,
    /// Recessed terminal well.
    pub well: Color,
    /// Primary text.
    pub text: Color,
    /// Finished state color; theme accent where the Dawsha 1 theme has no separate token.
    pub done: Color,
    /// Secondary text.
    pub text2: Color,
    /// Tertiary text.
    pub text3: Color,
    /// Standard border.
    pub line: Color,
    /// Emphasized border.
    pub line2: Color,
    /// Theme or accent color.
    pub accent: Color,
    /// Text over the accent.
    pub on_accent: Color,
    /// Working state color.
    pub working: Color,
    /// Error state color.
    pub err: Color,
    /// Needs-attention state color.
    pub needs: Color,
    /// Modal backdrop.
    pub scrim: Color,
    /// Selection fill.
    pub selection: Color,
    /// Default terminal foreground.
    pub term_fg: Color,
    /// Terminal color tokens for this theme.
    pub terminal: TerminalPalette,
    /// The Lantern themes' own colours and layers; nothing on every other theme.
    pub lantern: Option<lantern::Lantern>,
}

fn hex(rgb: u32) -> Color {
    Color::from_rgb(
        ((rgb >> 16) & 255) as f32 / 255.0,
        ((rgb >> 8) & 255) as f32 / 255.0,
        (rgb & 255) as f32 / 255.0,
    )
}

fn hexa(rgb: u32, alpha: f32) -> Color {
    let color = hex(rgb);
    Color { a: alpha, ..color }
}

mod accents;
mod data;
pub mod lantern;
pub(crate) mod tone;
#[cfg(test)]
pub(crate) use accents::{contrast, over};
pub use accents::{palette, swatch_id, swatched};
pub use tone::palette_of;

/// Corner radius of controls and panes.
pub const RADIUS_CONTROL: f32 = 8.0;
/// Corner radius of dialogs and popovers.
pub const RADIUS_POP: f32 = 12.0;
/// The launcher row of the top bar; menus open just under it.
pub const TOP_ROW: f32 = crate::ui::tokens::TOP_BAR;
/// The row of view switches (Home, Grid, ... Delivery) under the launchers.
pub const VIEW_ROW: f32 = 0.0;
/// Both rows of the top bar.
pub const TOP_BAR: f32 = TOP_ROW + VIEW_ROW;
/// Width of the right side panel: the Dawsha 1 side panel's default width.
pub const PANEL_WIDTH: f32 = 380.0;
/// Width of the session list.
pub const SIDEBAR: f32 = crate::ui::tokens::SIDEBAR;
/// Width of the folded session list.
pub const RAIL: f32 = 64.0;
/// Height of a pane's header.
/// The slim row above the work in the Sidebar frame.
pub const FRAME_BAR: f32 = 40.0;
pub const PANE_HEADER: f32 = crate::ui::pane::PANE_HEADER;
/// The height of an agent pane's footer.
pub const PANE_FOOT: f32 = crate::ui::pane::PANE_FOOT;
/// Gap between panes and around the grid.
pub const GAP: f32 = 8.0;
/// Padding inside a pane around the terminal text.
pub const PANE_PAD: f32 = 8.0;
/// Pip's size in the main window, in pixels: Dawsha 1's medium companion.
pub const COMPANION_SIZE: f32 = 64.0;

/// A model maker's mark; this PC's models have their own.
pub fn maker_mark(maker: dawsha_models::Maker, theme: Theme) -> (&'static str, Color, Color) {
    use dawsha_models::Maker;
    match maker {
        Maker::Local if theme.is_light() => ("L", hex(0x7a_4b_c4), hex(0xff_ff_ff)),
        Maker::Local => ("L", hex(0xc4_a7_ff), hex(0x1f_10_3d)),
        maker => mark(crate::model_list::kind_of(maker), theme),
    }
}

/// The colored letter mark for an agent kind, as (letter, background, foreground).
pub fn mark(kind: crate::pane::Kind, theme: Theme) -> (&'static str, Color, Color) {
    use crate::pane::Kind;
    let light = theme.is_light();
    match kind {
        Kind::Claude if light => ("C", hex(0xb9_4b_25), hex(0xff_ff_ff)),
        Kind::Claude => ("C", hex(0xe0_73_4a), hex(0x1b_0d_06)),
        Kind::Codex if light => ("X", hex(0x2b_33_40), hex(0xf1_f3_f7)),
        Kind::Codex => ("X", hex(0xe6_e9_ef), hex(0x1b_20_29)),
        Kind::Antigravity if light => ("A", hex(0x3b_6f_e0), hex(0xff_ff_ff)),
        Kind::Antigravity => ("A", hex(0x7d_a2_ff), hex(0x0a_1a_44)),
        Kind::Shell => (
            ">",
            palette(theme, Accent::Emerald).raised,
            palette(theme, Accent::Emerald).text2,
        ),
    }
}
