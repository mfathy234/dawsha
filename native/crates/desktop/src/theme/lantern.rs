//! The Lantern themes: a dark and a light ground lit by two chosen colours, with translucent layers over the light.

use super::{hex, hexa, Palette, TerminalPalette};
use crate::settings::{Settings, Theme};
use iced::Color;
use serde_json::{json, Map, Value};

/// One of the eight colours Main and Second choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tint {
    #[default]
    Green,
    Teal,
    Blue,
    Violet,
    Rose,
    Orange,
    Gold,
    Stone,
}

/// A tint's colours in one mode.
#[derive(Debug, Clone, Copy)]
pub struct Shades {
    /// As text and icons.
    pub ink: Color,
    /// As a solid fill.
    pub fill: Color,
    /// Text on the fill.
    pub on_fill: Color,
    /// In the light and in soft tints.
    pub key: Color,
}

impl Tint {
    /// Every tint, in the order Settings shows them.
    pub const ALL: [Tint; 8] = [
        Tint::Green,
        Tint::Teal,
        Tint::Blue,
        Tint::Violet,
        Tint::Rose,
        Tint::Orange,
        Tint::Gold,
        Tint::Stone,
    ];

    /// The identifier saved in settings.
    pub const fn id(self) -> &'static str {
        match self {
            Tint::Green => "green",
            Tint::Teal => "teal",
            Tint::Blue => "blue",
            Tint::Violet => "violet",
            Tint::Rose => "rose",
            Tint::Orange => "orange",
            Tint::Gold => "gold",
            Tint::Stone => "stone",
        }
    }

    /// The name Settings shows.
    pub const fn name(self) -> &'static str {
        match self {
            Tint::Green => "Green",
            Tint::Teal => "Teal",
            Tint::Blue => "Blue",
            Tint::Violet => "Violet",
            Tint::Rose => "Rose",
            Tint::Orange => "Orange",
            Tint::Gold => "Gold",
            Tint::Stone => "Stone",
        }
    }

    /// The tint a saved identifier names.
    pub fn from_id(id: &str) -> Option<Tint> {
        Tint::ALL.into_iter().find(|tint| tint.id() == id)
    }

    /// Dark ink and fill, dark text on it, dark key, light ink, light fill, light key.
    const fn row(self) -> [u32; 6] {
        match self {
            Tint::Green => [0x34d399, 0x06281c, 0x2fbf8a, 0x05583a, 0x0b7a53, 0x18a874],
            Tint::Teal => [0x4ccbd0, 0x04282b, 0x3cb2ba, 0x09535a, 0x10757c, 0x2096a0],
            Tint::Blue => [0x7fb0f5, 0x0a1f3d, 0x5c92e2, 0x184890, 0x2a66bd, 0x3c78d2],
            Tint::Violet => [0xb7a2f2, 0x22163f, 0x9680dc, 0x503795, 0x6b50b8, 0x8064cd],
            Tint::Rose => [0xf29ab2, 0x3a1220, 0xd67692, 0x852543, 0xb03e62, 0xcd5a7d],
            Tint::Orange => [0xf59a55, 0x33180a, 0xf08a3c, 0x7c3900, 0xb85a17, 0xe8853a],
            Tint::Gold => [0xe8c15a, 0x2e2305, 0xd6ac46, 0x5e4400, 0x8c660a, 0xcd9b28],
            Tint::Stone => [0xc9cec9, 0x1a1d1b, 0x96a59d, 0x3e4843, 0x56625c, 0x7d9187],
        }
    }

    /// This tint's colours on the dark or the light theme.
    pub fn shades(self, light: bool) -> Shades {
        let row = self.row();
        if light {
            Shades {
                ink: hex(row[3]),
                fill: hex(row[4]),
                on_fill: hex(0xff_ff_ff),
                key: hex(row[5]),
            }
        } else {
            Shades {
                ink: hex(row[0]),
                fill: hex(row[0]),
                on_fill: hex(row[1]),
                key: hex(row[2]),
            }
        }
    }
}

/// What the person chose for Lantern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefs {
    /// The main colour: buttons, the selected page, the key light.
    pub main: Tint,
    /// The second colour: "needs you", its glow and nearly full limits.
    pub second: Tint,
    /// Translucent layers over the ambient light; off draws plain opaque layers.
    pub glass: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            main: Tint::Green,
            second: Tint::Orange,
            glass: true,
        }
    }
}

impl Prefs {
    /// With `tint` as the main colour, unless the second colour already is it.
    pub fn with_main(self, tint: Tint) -> Prefs {
        if tint == self.second {
            self
        } else {
            Prefs { main: tint, ..self }
        }
    }

    /// With `tint` as the second colour, unless the main colour already is it.
    pub fn with_second(self, tint: Tint) -> Prefs {
        if tint == self.main {
            self
        } else {
            Prefs {
                second: tint,
                ..self
            }
        }
    }
}

/// A change Settings asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Main(Tint),
    Second(Tint),
    Glass(bool),
}

/// `prefs` after `change`; a colour the other row holds is refused.
pub fn changed(prefs: Prefs, change: Change) -> Prefs {
    match change {
        Change::Main(tint) => prefs.with_main(tint),
        Change::Second(tint) => prefs.with_second(tint),
        Change::Glass(glass) => Prefs { glass, ..prefs },
    }
}

/// Reads `lantern` from saved settings. Unknown colours fall back to Green and Orange, and the two never match.
pub(crate) fn parse(obj: &Map<String, Value>) -> Prefs {
    let saved = obj.get("lantern");
    let tint = |key: &str| {
        saved
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
            .and_then(Tint::from_id)
    };
    let main = tint("main").unwrap_or(Tint::Green);
    let second = match tint("second").unwrap_or(Tint::Orange) {
        second if second != main => second,
        _ if main == Tint::Orange => Tint::Green,
        _ => Tint::Orange,
    };
    let glass = saved
        .and_then(|v| v.get("glass"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Prefs {
        main,
        second,
        glass,
    }
}

/// Writes `lantern` into the settings being saved.
pub(crate) fn write(prefs: Prefs, obj: &mut Map<String, Value>) {
    obj.insert(
        "lantern".into(),
        json!({ "main": prefs.main.id(), "second": prefs.second.id(), "glass": prefs.glass }),
    );
}

/// The translucent layers, bottom to top.
#[derive(Debug, Clone, Copy)]
pub struct Glass {
    /// Top bar, sidebar and side panel.
    pub chrome: Color,
    /// Cards, panes and the open tab.
    pub card: Color,
    /// A raised or hovered part of a card.
    pub raised: Color,
    /// The same under the pointer.
    pub raised_hover: Color,
    /// The 1 px light along a card's top edge.
    pub hi: Color,
    /// Hairline edge.
    pub hair: Color,
}

/// What a Lantern palette carries beyond the shared tokens.
#[derive(Debug, Clone, Copy)]
pub struct Lantern {
    /// Main colour in the light and in soft tints.
    pub key: Color,
    /// Second colour in the light and in soft tints.
    pub second_key: Color,
    /// Main colour as text.
    pub accent_ink: Color,
    /// Second colour as text.
    pub second_ink: Color,
    /// Working yellow in soft tints.
    pub working_key: Color,
    /// Hairline edge.
    pub hair: Color,
    /// Neutral wash of hovered rows and quiet fills.
    pub wash: Color,
    /// The layers, when glass and light are on.
    pub glass: Option<Glass>,
}

/// Whether `theme` is one of the two Lantern themes.
pub const fn is_lantern(theme: Theme) -> bool {
    matches!(theme, Theme::Lantern | Theme::LanternLight)
}

/// Whether the ambient light and the glass layers are drawn: a Lantern theme, the switch on, no high contrast.
pub fn lit(settings: &Settings) -> bool {
    is_lantern(settings.theme) && settings.lantern.glass && !crate::ui::focus::high_contrast()
}

/// The palette the window draws with on a Lantern theme.
pub fn palette_of(settings: &Settings) -> Palette {
    palette(settings.theme, settings.lantern, lit(settings))
}

/// `over` at `share` on `under`, opaque.
pub(crate) fn over(under: Color, top: Color, share: f32) -> Color {
    Color::from_rgb(
        under.r + (top.r - under.r) * share,
        under.g + (top.g - under.g) * share,
        under.b + (top.b - under.b) * share,
    )
}

struct Ground {
    base: u32,
    chrome: (u32, f32, u32),
    card: (u32, f32, u32),
    pop: u32,
    well: u32,
    text: [u32; 3],
    line: u32,
    wash: u32,
    hair: f32,
    hi: f32,
    working: u32,
    working_key: u32,
    err: u32,
    good: u32,
    scrim: (u32, f32),
}

const DARK: Ground = Ground {
    base: 0x0b0d0c,
    chrome: (0x0c0e0d, 0.62, 0x111413),
    card: (0x181c1b, 0.52, 0x1a1d1c),
    pop: 0x1e2220,
    well: 0x0e100f,
    text: [0xecefec, 0xc2cac5, 0xabb4ae],
    line: 0x262a28,
    wash: 0xffffff,
    hair: 0.07,
    hi: 0.10,
    working: 0xf5b54a,
    working_key: 0xf5b54a,
    err: 0xfc9c9c,
    good: 0x34d399,
    scrim: (0x050606, 0.56),
};

const LIGHT: Ground = Ground {
    base: 0xdce2dd,
    chrome: (0xffffff, 0.42, 0xe9ede9),
    card: (0xffffff, 0.58, 0xf3f5f2),
    pop: 0xfafcfa,
    well: 0xf1f4f1,
    text: [0x141a17, 0x414b45, 0x4c5650],
    line: 0xcdd4cf,
    wash: 0x10201a,
    hair: 0.09,
    hi: 0.80,
    working: 0x6e4a00,
    working_key: 0xb47800,
    err: 0xa31f1f,
    good: 0x06603f,
    scrim: (0x1e2823, 0.36),
};

/// The Lantern palette for `theme` with the chosen colours; `glass` makes the chrome translucent and carries the layers.
pub fn palette(theme: Theme, prefs: Prefs, glass: bool) -> Palette {
    let light = theme.is_light();
    let g = if light { &LIGHT } else { &DARK };
    let (main, second) = (prefs.main.shades(light), prefs.second.shades(light));
    let base = hex(g.base);
    let wash = hex(g.wash);
    let surface = if glass {
        over(base, hex(g.card.0), g.card.1)
    } else {
        hex(g.card.2)
    };
    let layers = glass.then(|| Glass {
        chrome: hexa(g.chrome.0, g.chrome.1),
        card: hexa(g.card.0, g.card.1),
        raised: hexa(g.wash, 0.06),
        raised_hover: hexa(g.wash, 0.10),
        hi: hexa(0xff_ff_ff, g.hi),
        hair: hexa(g.wash, g.hair),
    });
    let terminal = terminal(light, main.ink);
    Palette {
        bg: base,
        chrome: layers.map_or(hex(g.chrome.2), |layers| layers.chrome),
        surface,
        raised: if light {
            over(surface, hex(0xff_ff_ff), 0.5)
        } else {
            over(surface, wash, 0.06)
        },
        pop: hex(g.pop),
        well: hex(g.well),
        text: hex(g.text[0]),
        done: hex(g.good),
        text2: hex(g.text[1]),
        text3: hex(g.text[2]),
        line: hex(g.line),
        line2: hexa(g.wash, 0.16),
        accent: main.fill,
        on_accent: main.on_fill,
        working: hex(g.working),
        err: hex(g.err),
        needs: second.fill,
        scrim: hexa(g.scrim.0, g.scrim.1),
        selection: terminal.selection,
        term_fg: terminal.foreground,
        terminal,
        lantern: Some(Lantern {
            key: main.key,
            second_key: second.key,
            accent_ink: main.ink,
            second_ink: second.ink,
            working_key: hex(g.working_key),
            hair: hexa(g.wash, g.hair),
            wash,
            glass: layers,
        }),
    }
}

fn terminal(light: bool, cursor: Color) -> TerminalPalette {
    let c = if light {
        [
            0xf1f4f1, 0x1b2027, 0x1b2027, 0xa31f1f, 0x116329, 0x6b4300, 0x0a58c2, 0x7043a0,
            0x17707a, 0x566377, 0x414b45, 0x8e1b1b, 0x0e5423, 0x5a3800, 0x084a9f, 0x5e3788,
            0x125d66, 0x566377,
        ]
    } else {
        [
            0x0e100f, 0xdaddd9, 0x232625, 0xfc9c9c, 0x34d399, 0xf5b54a, 0x7fb0f5, 0xb7a2f2,
            0x4fd1e0, 0xdaddd9, 0x8d9690, 0xfdb5b5, 0x6ee7b7, 0xfcd34d, 0xa5c8f8, 0xcdbdf6,
            0x7fe0ea, 0xf3f5f3,
        ]
    }
    .map(hex);
    let mut terminal = TerminalPalette {
        background: c[0],
        foreground: c[1],
        cursor,
        cursor_accent: c[0],
        selection: over(c[0], c[1], 0.16),
        black: c[2],
        red: c[3],
        green: c[4],
        yellow: c[5],
        blue: c[6],
        magenta: c[7],
        cyan: c[8],
        white: c[9],
        bright_black: c[10],
        bright_red: c[11],
        bright_green: c[12],
        bright_yellow: c[13],
        bright_blue: c[14],
        bright_magenta: c[15],
        bright_cyan: c[16],
        bright_white: c[17],
    };
    terminal.selection = super::accents::selection_for(cursor, terminal);
    terminal
}

#[cfg(test)]
mod tests;
