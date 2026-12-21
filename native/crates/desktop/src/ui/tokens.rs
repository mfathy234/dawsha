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
