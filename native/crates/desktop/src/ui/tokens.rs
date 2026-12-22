//! Design tokens from the Electron app's `styles.css` and `board.css`: spacing, radii, sizes and type.
//! Colours live in the theme palette; these are the theme-independent measures.

/// Spacing scale (`--sp-1` to `--sp-8`).
pub const SP1: f32 = 4.0;
/// 8 px.
pub const SP2: f32 = 8.0;
/// 12 px.
pub const SP3: f32 = 12.0;
/// 16 px.
pub const SP4: f32 = 16.0;
/// 20 px.
pub const SP5: f32 = 20.0;
/// 24 px.
pub const SP6: f32 = 24.0;
/// 32 px.
pub const SP7: f32 = 32.0;
/// 48 px.
pub const SP8: f32 = 48.0;

/// Corner radius of fields and small controls (`--r-control`).
pub const R_CONTROL: f32 = 8.0;
/// Corner radius of list rows and tiles (`--r-tile`).
pub const R_TILE: f32 = 12.0;
/// Corner radius of popovers and menus (`--r-pop`).
pub const R_POP: f32 = 14.0;
/// Corner radius of cards (`--r-card`).
pub const R_CARD: f32 = 18.0;
/// Fully round: chips, pills and round buttons (`--r-pill`).
pub const R_PILL: f32 = 999.0;

/// Control heights (`--h-sm`, `--h-md`, `--h-lg`).
pub const H_SM: f32 = 24.0;
/// 28 px.
pub const H_MD: f32 = 28.0;
/// 32 px.
pub const H_LG: f32 = 32.0;

/// Type scale (`--fs-0` to `--fs-5`): captions.
pub const FS0: f32 = 11.0;
/// Secondary text and chips.
pub const FS1: f32 = 12.0;
/// Body text and buttons.
pub const FS2: f32 = 13.0;
/// Card titles and emphasised body.
pub const FS3: f32 = 14.0;
/// Section and dialog titles.
pub const FS4: f32 = 20.0;
/// Page titles.
pub const FS5: f32 = 28.0;

/// Half step: between segments, nav pills and tabs.
pub const SP_H: f32 = 2.0;

/// Search-hit highlight and tiny marks.
pub const R_MICRO: f32 = 4.0;
/// File-status badges, edited cells and agent marks.
pub const R_BADGE: f32 = 6.0;
/// Pane-strip tabs.
pub const R_TAB: f32 = 10.0;

/// Extra-small control height (counters, small chips).
pub const H_XS: f32 = 20.0;
/// Extra-large control height (the top bar's New session button, form fields).
pub const H_XL: f32 = 36.0;

/// Height of the single app top bar.
pub const TOP_BAR: f32 = 48.0;
/// Width of the left project sidebar.
pub const SIDEBAR: f32 = 272.0;
/// Default width of the side panel.
pub const SIDE_PANEL: f32 = 380.0;
/// The side panel's tabs: an icon over a word.
pub const PANEL_TAB: f32 = 52.0;
/// Height of a single-line list row.
pub const ROW: f32 = 40.0;
/// Height of a two-line list row.
pub const ROW_TALL: f32 = 52.0;
/// Minimum height of a settings row inside a panel.
pub const ROW_SETTING: f32 = 56.0;
/// Width of a confirmation dialog.
pub const DIALOG: f32 = 460.0;
/// Widest a paragraph may run.
pub const MEASURE: f32 = 640.0;

/// Icon sizes: inside chips, small buttons, tabs and pane headers.
pub const ICON_SM: f32 = 14.0;
/// Default icon size.
pub const ICON_MD: f32 = 16.0;
/// Top-bar utilities and the file rail.
pub const ICON_LG: f32 = 18.0;
/// Empty-state marks.
pub const ICON_XL: f32 = 20.0;
