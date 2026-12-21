//! Quiet Slate: the native app's colors and sizes (mockup "Dawsha Native: UI directions", direction A).

use crate::settings::Theme;
use iced::Color;

/// Every color the window draws with, for one theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub chrome: Color,
    pub surface: Color,
    pub raised: Color,
    pub pop: Color,
    pub well: Color,
    pub text: Color,
    pub text2: Color,
    pub text3: Color,
    pub line: Color,
    pub line2: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub working: Color,
    pub err: Color,
    pub needs: Color,
    pub scrim: Color,
    pub selection: Color,
    pub term_fg: Color,
}

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

const fn hexa(rgb: u32, alpha: f32) -> Color {
    let c = hex(rgb);
    Color { a: alpha, ..c }
}

const DARK: Palette = Palette {
    bg: hex(0x12_14_19),
    chrome: hex(0x16_19_1f),
    surface: hex(0x1b_1f_26),
    raised: hex(0x20_25_2d),
    pop: hex(0x2a_30_3b),
    well: hex(0x0f_11_15),
    text: hex(0xe8_eb_f1),
    text2: hex(0xaa_b3_c3),
    text3: hex(0x8c_96_a8),
    line: hexa(0xff_ff_ff, 0.08),
    line2: hexa(0xff_ff_ff, 0.18),
    accent: hex(0x34_d3_99),
    on_accent: hex(0x04_26_1b),
    working: hex(0x72_b4_ff),
    err: hex(0xff_8c_8c),
    needs: hex(0xff_a5_4f),
    scrim: hexa(0x05_07_0a, 0.76),
    selection: hexa(0x34_d3_99, 0.30),
    term_fg: hex(0xd9_de_e8),
};

const LIGHT: Palette = Palette {
    bg: hex(0xe6_e9_ef),
    chrome: hex(0xef_f1_f5),
    surface: hex(0xfb_fc_fd),
    raised: hex(0xee_f0_f4),
    pop: hex(0xff_ff_ff),
    well: hex(0xfd_fd_fe),
    text: hex(0x14_1a_22),
    text2: hex(0x3d_48_59),
    text3: hex(0x56_61_74),
    line: hexa(0x15_1b_23, 0.08),
    line2: hexa(0x15_1b_23, 0.22),
    accent: hex(0x0b_7a_52),
    on_accent: hex(0xff_ff_ff),
    working: hex(0x1f_5f_bf),
    err: hex(0xb3_26_1e),
    needs: hex(0x9a_4a_00),
    scrim: hexa(0x14_1a_22, 0.40),
    selection: hexa(0x0b_7a_52, 0.25),
    term_fg: hex(0x1d_24_30),
};

/// The palette for a theme.
pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

/// Corner radius of controls and panes.
pub const RADIUS_CONTROL: f32 = 8.0;
/// Corner radius of dialogs and popovers.
pub const RADIUS_POP: f32 = 12.0;
/// The launcher row of the top bar; menus open just under it.
pub const TOP_ROW: f32 = 44.0;
/// The row of view switches (Home, Grid, ... Delivery) under the launchers.
pub const VIEW_ROW: f32 = 34.0;
/// Both rows of the top bar.
pub const TOP_BAR: f32 = TOP_ROW + VIEW_ROW;
/// Width of the right side panel: the Electron side panel's default width.
pub const PANEL_WIDTH: f32 = 380.0;
/// Width of the session list.
pub const SIDEBAR: f32 = 220.0;
/// Height of a pane's header.
pub const PANE_HEADER: f32 = 28.0;
/// Gap between panes and around the grid.
pub const GAP: f32 = 8.0;
/// Padding inside a pane around the terminal text.
pub const PANE_PAD: f32 = 8.0;
/// Pip's size in the main window, in pixels: Electron's medium companion.
pub const COMPANION_SIZE: f32 = 64.0;

/// The colored letter mark for an agent kind, as (letter, background, foreground).
pub fn mark(kind: crate::pane::Kind, theme: Theme) -> (&'static str, Color, Color) {
    use crate::pane::Kind;
    let light = theme == Theme::Light;
    match kind {
        Kind::Claude if light => ("C", hex(0xb9_4b_25), hex(0xff_ff_ff)),
        Kind::Claude => ("C", hex(0xe0_73_4a), hex(0x1b_0d_06)),
        Kind::Codex if light => ("X", hex(0x2b_33_40), hex(0xf1_f3_f7)),
        Kind::Codex => ("X", hex(0xe6_e9_ef), hex(0x1b_20_29)),
        Kind::Antigravity if light => ("A", hex(0x3b_6f_e0), hex(0xff_ff_ff)),
        Kind::Antigravity => ("A", hex(0x7d_a2_ff), hex(0x0a_1a_44)),
        Kind::Shell => (">", palette(theme).raised, palette(theme).text2),
    }
}
