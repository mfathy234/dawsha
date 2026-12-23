//! The theme's derived colours: every soft fill, hover layer and anchor colour the components use,
//! computed once from the palette so screens never mix colours themselves.

use crate::theme::Palette;
use iced::Color;

/// `pct`% of `a` over `b`, opaque.
pub fn mix(a: Color, b: Color, pct: f32) -> Color {
    let t = pct / 100.0;
    Color::from_rgb(
        a.r * t + b.r * (1.0 - t),
        a.g * t + b.g * (1.0 - t),
        a.b * t + b.b * (1.0 - t),
    )
}

/// `color` at `pct`% of its alpha.
pub fn alpha(color: Color, pct: f32) -> Color {
    Color {
        a: color.a * pct / 100.0,
        ..color
    }
}

const WHITE: Color = Color::WHITE;
const BLACK: Color = Color::BLACK;

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// Every colour the components draw with, for one palette.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// The theme palette the rest is derived from.
    pub p: Palette,
    /// Whether this is a light theme.
    pub light: bool,
    /// Hover layer on neutral surfaces.
    pub hover: Color,
    /// Pressed layer on neutral surfaces.
    pub press: Color,
    /// Soft neutral fill of chips, tracks and tiles.
    pub fill_neutral: Color,
    /// The fill behind the open tab.
    pub tab_fill: Color,
    /// Hairline border.
    pub line: Color,
    /// Stronger border of buttons, fields and overlays.
    pub line_strong: Color,
    /// The quiet ring of panes, floating panels and raised selections.
    pub ring: Color,
    /// The rule where two regions of the window meet.
    pub seam: Color,
    /// The ring of the focused pane.
    pub pane_ring: Color,
    /// The ring of a selected segment on a quiet track.
    pub sel_ring: Color,
    /// The edge of a picker's trigger.
    pub field_ring: Color,
    /// The edge of a field being typed in.
    pub field_focus: Color,
    /// The ring of a pane that needs the user.
    pub needs_ring: Color,
    /// Accent used as text.
    pub accent_ink: Color,
    /// Soft accent fill: selected items and working chips.
    pub accent_soft: Color,
    /// Soft accent fill under the pointer.
    pub accent_soft_hover: Color,
    /// Solid accent under the pointer.
    pub accent_hover: Color,
    /// Solid accent while pressed.
    pub accent_press: Color,
    /// Needs-you text.
    pub needs_ink: Color,
    /// Needs-you soft fill.
    pub needs_soft: Color,
    /// Error soft fill.
    pub danger_soft: Color,
    /// Done soft fill.
    pub done_soft: Color,
    /// Working soft fill.
    pub working_soft: Color,
    /// Destructive button fill.
    pub danger_fill: Color,
    /// Text on the destructive fill.
    pub on_danger_fill: Color,
    /// Striped-bar colours.
    pub stripe_a: Color,
    /// Second stripe colour.
    pub stripe_b: Color,
    /// Anchor card gradient start.
    pub anchor_from: Color,
    /// Anchor card gradient end.
    pub anchor_to: Color,
    /// The flat fill of the focused pane's header.
    pub anchor_flat: Color,
    /// Text on anchor cards.
    pub anchor_ink: Color,
    /// Secondary text on anchor cards.
    pub anchor_muted: Color,
    /// Tile border on anchor cards.
    pub anchor_line: Color,
    /// Tile fill on anchor cards.
    pub anchor_fill: Color,
    /// Keyboard focus ring.
    pub focus: Color,
    /// Shadow colour.
    pub shadow: Color,
}

impl Look {
    /// Derives every component colour from `p`.
    pub fn new(p: Palette) -> Self {
        let lum = 0.2126 * p.bg.r + 0.7152 * p.bg.g + 0.0722 * p.bg.b;
        let light = lum > 0.5;
        let anchor_to = rgb(0x14, 0x16, 0x1b);
        let needs_ink = if light {
            rgb(0x9a, 0x4a, 0x00)
        } else {
            p.needs
        };
        let border = Color { a: 1.0, ..p.line };
        let wash = |dark: f32, pale: f32| {
            if light {
                alpha(rgb(24, 28, 40), pale)
            } else {
                alpha(WHITE, dark)
            }
        };
        let look = Self {
            p,
            light,
            hover: alpha(p.text, if light { 5.0 } else { 7.0 }),
            press: alpha(p.text, if light { 10.0 } else { 12.0 }),
            fill_neutral: alpha(p.text, 8.0),
            tab_fill: alpha(p.text, if light { 9.0 } else { 11.0 }),
            line: alpha(border, if light { 75.0 } else { 82.0 }),
            line_strong: border,
            ring: wash(6.0, 10.0),
            seam: wash(7.0, 12.0),
            pane_ring: wash(24.0, 32.0),
            sel_ring: wash(12.0, 10.0),
            // The well under a field marks it; the edge only finishes it.
            field_ring: wash(9.0, 14.0),
            field_focus: wash(26.0, 34.0),
            needs_ring: if light {
                rgb(0xc2, 0x62, 0x0a)
            } else {
                p.needs
            },
            accent_ink: if light {
                mix(p.accent, BLACK, 86.0)
            } else {
                mix(p.accent, WHITE, 84.0)
            },
            accent_soft: mix(p.accent, p.surface, 14.0),
            accent_soft_hover: mix(p.accent, p.surface, 22.0),
            accent_hover: mix(p.accent, WHITE, 88.0),
            accent_press: mix(p.accent, BLACK, 90.0),
            needs_ink,
            needs_soft: mix(p.needs, p.surface, 14.0),
            danger_soft: mix(p.err, p.surface, 14.0),
            done_soft: mix(p.done, p.surface, 14.0),
            working_soft: mix(p.working, p.surface, 14.0),
            danger_fill: if light { p.err } else { rgb(0xd6, 0x39, 0x3f) },
            on_danger_fill: WHITE,
            stripe_a: p.accent,
            stripe_b: mix(p.accent, WHITE, 65.0),
            anchor_from: mix(p.accent, anchor_to, 16.0),
            anchor_to,
            anchor_flat: rgb(0x26, 0x2b, 0x34),
            anchor_ink: rgb(0xe8, 0xeb, 0xf1),
            anchor_muted: rgb(0x9a, 0xa3, 0xb2),
            anchor_line: alpha(WHITE, 12.0),
            anchor_fill: alpha(WHITE, 5.0),
            // Neutral: a green outline reads as decoration, and green belongs to the main buttons.
            focus: alpha(p.text, if light { 62.0 } else { 55.0 }),
            shadow: if light {
                rgb(24, 28, 40)
            } else {
                rgb(4, 6, 10)
            },
        };
        if super::focus::high_contrast() {
            look.contrasted()
        } else {
            look
        }
    }

    /// Windows high contrast: every edge and the focus ring in colours that stand out.
    fn contrasted(self) -> Self {
        let edge = mix(self.p.text, self.p.surface, 60.0);
        Self {
            line: edge,
            line_strong: edge,
            ring: edge,
            seam: edge,
            field_ring: edge,
            field_focus: self.p.text,
            sel_ring: edge,
            pane_ring: self.p.text,
            focus: self.p.text,
            ..self
        }
    }
}

/// The text colours a component or screen may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// Primary text.
    Text,
    /// Secondary text.
    Text2,
    /// Tertiary text.
    Text3,
    /// Accent text.
    Accent,
    /// Needs-you text.
    Needs,
    /// Working text.
    Working,
    /// Done text.
    Done,
    /// Error text.
    Danger,
    /// Text on an accent fill.
    OnAccent,
    /// Text on an anchor card.
    Anchor,
    /// Secondary text on an anchor card.
    AnchorMuted,
}

impl Look {
    /// The colour of `ink` in this theme.
    pub fn ink(&self, ink: Ink) -> Color {
        match ink {
            Ink::Text => self.p.text,
            Ink::Text2 => self.p.text2,
            Ink::Text3 => self.p.text3,
            Ink::Accent => self.accent_ink,
            Ink::Needs => self.needs_ink,
            Ink::Working => self.p.working,
            Ink::Done => self.p.done,
            Ink::Danger => self.p.err,
            Ink::OnAccent => self.p.on_accent,
            Ink::Anchor => self.anchor_ink,
            Ink::AnchorMuted => self.anchor_muted,
        }
    }
}

impl From<Palette> for Look {
    fn from(p: Palette) -> Self {
        Look::new(p)
    }
}

impl Look {
    /// The colours for controls sitting on an anchor gradient (Home anchor cards, the focused
    /// pane header): text and icons in the anchor inks, raised parts a lighter
    /// shade of the gradient so the light ink stays readable on them, hover and press as light washes.
    pub fn on_anchor(&self) -> Look {
        let mut look = *self;
        look.p.text = self.anchor_ink;
        look.p.text2 = self.anchor_muted;
        look.p.text3 = self.anchor_muted;
        look.p.surface = mix(Color::WHITE, self.anchor_to, 14.0);
        // Selected segments and tooltips would otherwise stay light under the light ink.
        look.p.pop = look.p.surface;
        look.hover = alpha(Color::WHITE, 10.0);
        look.press = alpha(Color::WHITE, 16.0);
        look
    }
}
