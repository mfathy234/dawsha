//! The Lantern family: Lantern and its sisters, each with its own ground, own two colours and own light.

use super::{hex, Ground, Prefs, Shades, Tint, DARK, LIGHT};
use super::{late, printed};
use crate::settings::Theme;
use iced::Color;

/// One member of the family. Each has a dark and a light theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Member {
    #[default]
    Lantern,
    Harbor,
    Hearth,
    Aurora,
    Blossom,
    Eclipse,
    Reef,
    Dusk,
    Glacier,
    Fold,
    Crystal,
    Notebook,
    Chalkboard,
    Corkboard,
    Frontpage,
    Pixel,
}

/// How many sisters Lantern has.
pub const SISTERS: usize = Member::ALL.len() - 1;

/// The two colours a sister was given; nothing is that sister's own colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pick {
    pub main: Option<Tint>,
    pub second: Option<Tint>,
}

/// A sister's untouched colours in one mode.
struct Own {
    ink: u32,
    fill: u32,
    on_fill: u32,
    second: u32,
    glow: [u32; 2],
}

impl Member {
    /// Every member, in the order Settings shows them.
    pub const ALL: [Member; 16] = [
        Member::Lantern,
        Member::Harbor,
        Member::Hearth,
        Member::Aurora,
        Member::Blossom,
        Member::Eclipse,
        Member::Reef,
        Member::Dusk,
        Member::Glacier,
        Member::Fold,
        Member::Crystal,
        Member::Notebook,
        Member::Chalkboard,
        Member::Corkboard,
        Member::Frontpage,
        Member::Pixel,
    ];

    /// The member `theme` belongs to; Lantern for a theme outside the family.
    pub const fn of(theme: Theme) -> Member {
        match theme {
            Theme::Harbor | Theme::HarborLight => Member::Harbor,
            Theme::Hearth | Theme::HearthLight => Member::Hearth,
            Theme::Aurora | Theme::AuroraLight => Member::Aurora,
            Theme::Blossom | Theme::BlossomLight => Member::Blossom,
            Theme::Eclipse | Theme::EclipseLight => Member::Eclipse,
            Theme::Reef | Theme::ReefLight => Member::Reef,
            Theme::Dusk | Theme::DuskLight => Member::Dusk,
            Theme::Glacier | Theme::GlacierLight => Member::Glacier,
            Theme::Fold | Theme::FoldLight => Member::Fold,
            Theme::Crystal | Theme::CrystalLight => Member::Crystal,
            Theme::Notebook | Theme::NotebookLight => Member::Notebook,
            Theme::Chalkboard | Theme::ChalkboardLight => Member::Chalkboard,
            Theme::Corkboard | Theme::CorkboardLight => Member::Corkboard,
            Theme::Frontpage | Theme::FrontpageLight => Member::Frontpage,
            Theme::Pixel | Theme::PixelLight => Member::Pixel,
            _ => Member::Lantern,
        }
    }

    /// This member's dark or light theme.
    pub const fn theme(self, light: bool) -> Theme {
        match (self, light) {
            (Member::Lantern, false) => Theme::Lantern,
            (Member::Lantern, true) => Theme::LanternLight,
            (Member::Harbor, false) => Theme::Harbor,
            (Member::Harbor, true) => Theme::HarborLight,
            (Member::Hearth, false) => Theme::Hearth,
            (Member::Hearth, true) => Theme::HearthLight,
            (Member::Aurora, false) => Theme::Aurora,
            (Member::Aurora, true) => Theme::AuroraLight,
            (Member::Blossom, false) => Theme::Blossom,
            (Member::Blossom, true) => Theme::BlossomLight,
            (Member::Eclipse, false) => Theme::Eclipse,
            (Member::Eclipse, true) => Theme::EclipseLight,
            (Member::Reef, false) => Theme::Reef,
            (Member::Reef, true) => Theme::ReefLight,
            (Member::Dusk, false) => Theme::Dusk,
            (Member::Dusk, true) => Theme::DuskLight,
            (Member::Glacier, false) => Theme::Glacier,
            (Member::Glacier, true) => Theme::GlacierLight,
            (Member::Fold, false) => Theme::Fold,
            (Member::Fold, true) => Theme::FoldLight,
            (Member::Crystal, false) => Theme::Crystal,
            (Member::Crystal, true) => Theme::CrystalLight,
            (Member::Notebook, false) => Theme::Notebook,
            (Member::Notebook, true) => Theme::NotebookLight,
            (Member::Chalkboard, false) => Theme::Chalkboard,
            (Member::Chalkboard, true) => Theme::ChalkboardLight,
            (Member::Corkboard, false) => Theme::Corkboard,
            (Member::Corkboard, true) => Theme::CorkboardLight,
            (Member::Frontpage, false) => Theme::Frontpage,
            (Member::Frontpage, true) => Theme::FrontpageLight,
            (Member::Pixel, false) => Theme::Pixel,
            (Member::Pixel, true) => Theme::PixelLight,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Member::Lantern => "Lantern",
            Member::Harbor => "Harbor",
            Member::Hearth => "Hearth",
            Member::Aurora => "Aurora",
            Member::Blossom => "Blossom",
            Member::Eclipse => "Eclipse",
            Member::Reef => "Reef",
            Member::Dusk => "Dusk",
            Member::Glacier => "Glacier",
            Member::Fold => "Fold",
            Member::Crystal => "Crystal",
            Member::Notebook => "Notebook",
            Member::Chalkboard => "Chalkboard",
            Member::Corkboard => "Cork board",
            Member::Frontpage => "Front page",
            Member::Pixel => "Pixel",
        }
    }

    /// The line under the name in Settings.
    pub const fn tagline(self) -> &'static str {
        match self {
            Member::Lantern => "A lamp above, on dark green",
            Member::Harbor => "Moonlight over water, one warm lamp on the quay",
            Member::Hearth => "Embers low in the corner, on dark brown",
            Member::Aurora => "A ribbon of teal and violet across a night sky",
            Member::Blossom => "Soft petals of pink, one gold lamp behind them",
            Member::Eclipse => "A thin ring of pale light around a hidden sun",
            Member::Reef => "A slow glow rising from below, on deep sea ink",
            Member::Dusk => "The last line of light along the horizon",
            Member::Glacier => "Pale light down one crevasse, on blue slate",
            Member::Fold => "A crease of amethyst in dark graphite",
            Member::Crystal => "Clear panes of glass over soft colour",
            Member::Notebook => "Lined paper, a blue pen and handwriting",
            Member::Chalkboard => "Chalk on slate; a white board and markers by day",
            Member::Corkboard => "Sheets pinned to cork, and tasks on sticky notes",
            Member::Frontpage => "A newspaper: headlines, thick rules, black on newsprint",
            Member::Pixel => "An old game console: stepped corners and energy bars",
        }
    }

    /// The key of a sister's colours in saved settings; Lantern's are saved beside them.
    pub(super) const fn key(self) -> &'static str {
        match self {
            Member::Lantern => "lantern",
            Member::Harbor => "harbor",
            Member::Hearth => "hearth",
            Member::Aurora => "aurora",
            Member::Blossom => "blossom",
            Member::Eclipse => "eclipse",
            Member::Reef => "reef",
            Member::Dusk => "dusk",
            Member::Glacier => "glacier",
            Member::Fold => "fold",
            Member::Crystal => "crystal",
            Member::Notebook => "notebook",
            Member::Chalkboard => "chalkboard",
            Member::Corkboard => "corkboard",
            Member::Frontpage => "frontpage",
            Member::Pixel => "pixel",
        }
    }

    /// Where a sister's colours sit in [`Prefs::sisters`].
    pub(super) const fn sister(self) -> Option<usize> {
        match self {
            Member::Lantern => None,
            Member::Harbor => Some(0),
            Member::Hearth => Some(1),
            Member::Aurora => Some(2),
            Member::Blossom => Some(3),
            Member::Eclipse => Some(4),
            Member::Reef => Some(5),
            Member::Dusk => Some(6),
            Member::Glacier => Some(7),
            Member::Fold => Some(8),
            Member::Crystal => Some(9),
            Member::Notebook => Some(10),
            Member::Chalkboard => Some(11),
            Member::Corkboard => Some(12),
            Member::Frontpage => Some(13),
            Member::Pixel => Some(14),
        }
    }

    pub(super) const fn ground(self, light: bool) -> &'static Ground {
        match (self, light) {
            (Member::Lantern, false) => &DARK,
            (Member::Lantern, true) => &LIGHT,
            (Member::Harbor, false) => &HARBOR_DARK,
            (Member::Harbor, true) => &HARBOR_LIGHT,
            (Member::Hearth, false) => &HEARTH_DARK,
            (Member::Hearth, true) => &HEARTH_LIGHT,
            (Member::Aurora, false) => &AURORA_DARK,
            (Member::Aurora, true) => &AURORA_LIGHT,
            (Member::Blossom, false) => &BLOSSOM_DARK,
            (Member::Blossom, true) => &BLOSSOM_LIGHT,
            (Member::Eclipse, false) => &ECLIPSE_DARK,
            (Member::Eclipse, true) => &ECLIPSE_LIGHT,
            (Member::Reef, false) => &late::REEF_DARK,
            (Member::Reef, true) => &late::REEF_LIGHT,
            (Member::Dusk, false) => &late::DUSK_DARK,
            (Member::Dusk, true) => &late::DUSK_LIGHT,
            (Member::Glacier, false) => &late::GLACIER_DARK,
            (Member::Glacier, true) => &late::GLACIER_LIGHT,
            (Member::Fold, false) => &late::FOLD_DARK,
            (Member::Fold, true) => &late::FOLD_LIGHT,
            (Member::Crystal, false) => &late::CRYSTAL_DARK,
            (Member::Crystal, true) => &late::CRYSTAL_LIGHT,
            (Member::Notebook, false) => &late::NOTEBOOK_DARK,
            (Member::Notebook, true) => &late::NOTEBOOK_LIGHT,
            (Member::Chalkboard, false) => &late::CHALKBOARD_DARK,
            (Member::Chalkboard, true) => &late::CHALKBOARD_LIGHT,
            (Member::Corkboard, false) => &late::CORKBOARD_DARK,
            (Member::Corkboard, true) => &late::CORKBOARD_LIGHT,
            (Member::Frontpage, false) => &printed::FRONTPAGE_DARK,
            (Member::Frontpage, true) => &printed::FRONTPAGE_LIGHT,
            (Member::Pixel, false) => &printed::PIXEL_DARK,
            (Member::Pixel, true) => &printed::PIXEL_LIGHT,
        }
    }

    const fn own_row(self, light: bool) -> Option<Own> {
        let (ink, fill, on_fill, second, glow) = match (self, light) {
            (Member::Lantern, _) => return None,
            (Member::Harbor, false) => {
                (0x8cc4ff, 0x8cc4ff, 0x071d36, 0xf2b45c, [0x6ea5eb, 0xf2b45c])
            }
            (Member::Harbor, true) => {
                (0x0f4a86, 0x1d5fa6, 0xffffff, 0x7a4300, [0x4a86cf, 0xe29634])
            }
            (Member::Hearth, false) => {
                (0xf6b26b, 0xf0a45a, 0x331a05, 0xff9db0, [0xec6828, 0xf0a45a])
            }
            (Member::Hearth, true) => {
                (0x7e3a05, 0xa34e10, 0xffffff, 0x93204a, [0xe26226, 0xeca056])
            }
            (Member::Aurora, false) => {
                (0x7fe0d2, 0x7fe0d2, 0x06302b, 0xffb27a, [0x4cd6be, 0x8e6ef0])
            }
            (Member::Aurora, true) => {
                (0x0c5b53, 0x12746a, 0xffffff, 0x8a3c00, [0x22b29c, 0x8662e4])
            }
            (Member::Blossom, false) => {
                (0xf7a8c4, 0xf7a8c4, 0x3a1024, 0xf0c46c, [0xf07aa6, 0xf0c46c])
            }
            (Member::Blossom, true) => {
                (0x8e2a56, 0xa93a69, 0xffffff, 0x6e4b00, [0xe8709c, 0xe0ae4a])
            }
            (Member::Eclipse, false) => {
                (0xf3d9a0, 0xf3d9a0, 0x2a1e05, 0xff9a5c, [0xf3d9a0, 0xff9a5c])
            }
            (Member::Eclipse, true) => {
                (0x5e4400, 0x7a5a0a, 0xffffff, 0x8f3300, [0xb98a1e, 0xe8853a])
            }
            (Member::Reef, false) => (0x6fd6c8, 0x5fcfc0, 0x06201d, 0xf0a184, [0x2fb8a8, 0xf0a184]),
            (Member::Reef, true) => (0x095f57, 0x0f7a70, 0xf2fbf9, 0x9a3c1f, [0x7fd8c8, 0xf0a184]),
            (Member::Dusk, false) => (0xc0b1ee, 0xb7a6e8, 0x1a1433, 0xf0b089, [0x9a7fc0, 0xe09a78]),
            (Member::Dusk, true) => (0x5a40a6, 0x6247b0, 0xf6f2ff, 0x8e3f19, [0xc9b6ee, 0xf2c0a2]),
            (Member::Glacier, false) => {
                (0xafd9f0, 0xa6d3ec, 0x0b2230, 0xe6a3c6, [0xbfe4f5, 0x6fa6c8])
            }
            (Member::Glacier, true) => {
                (0x14577e, 0x1c6a94, 0xf0f9ff, 0x8a2f61, [0xffffff, 0x9cc4dc])
            }
            (Member::Fold, false) => (0xccb6f7, 0xbba2eb, 0x27193b, 0xf1b487, [0xc6a0f6, 0xac83d2]),
            (Member::Fold, true) => (0x63418f, 0x69459a, 0xfbf8ff, 0x904519, [0xa785d4, 0x9264bf]),
            (Member::Crystal, false) => {
                (0xa9c8ff, 0xa9c8ff, 0x0b1c3d, 0xffb8d2, [0x4a7dff, 0xff7ab0])
            }
            (Member::Crystal, true) => {
                (0x173f8f, 0x2a5cc4, 0xffffff, 0x8a1f52, [0x5a94ff, 0xff8fbe])
            }
            (Member::Notebook, false) => {
                (0x6cc4ff, 0x1571b8, 0xffffff, 0xffbd7a, [0x1571b8, 0xffbd7a])
            }
            (Member::Notebook, true) => {
                (0x2430c0, 0x2f3bd0, 0xffffff, 0x8f3d00, [0x2f3bd0, 0xf59a3a])
            }
            (Member::Chalkboard, false) => {
                (0xffe48f, 0xf4f2e8, 0x22302b, 0xffb59c, [0xf4f2e8, 0xffb59c])
            }
            (Member::Chalkboard, true) => {
                (0x0a53af, 0x0a53af, 0xffffff, 0xb3261a, [0x0a53af, 0xb3261a])
            }
            (Member::Corkboard, false) => {
                (0x8cc7ff, 0x1f6fb8, 0xffffff, 0xffb59a, [0x1f6fb8, 0xffb59a])
            }
            (Member::Corkboard, true) => {
                (0x14508f, 0x1b5fa6, 0xffffff, 0x8a2d0a, [0x1b5fa6, 0xe8763c])
            }
            (Member::Frontpage, false) => {
                (0xece5d3, 0xece5d3, 0x181612, 0xf29486, [0xece5d3, 0xf29486])
            }
            (Member::Frontpage, true) => {
                (0x1b1916, 0x1b1916, 0xf7f2e6, 0x9c1f17, [0x1b1916, 0x9c1f17])
            }
            (Member::Pixel, false) => {
                (0xffd166, 0xffd166, 0x2a1d00, 0xff8f9c, [0xffd166, 0xff8f9c])
            }
            (Member::Pixel, true) => (0x24532f, 0x24532f, 0xeef5d3, 0x8c2f1b, [0x24532f, 0x8c2f1b]),
        };
        Some(Own {
            ink,
            fill,
            on_fill,
            second,
            glow,
        })
    }

    /// The untouched main and second colours.
    pub fn own(self, light: bool) -> (Shades, Shades) {
        let Some(own) = self.own_row(light) else {
            let prefs = Prefs::default();
            return (prefs.main.shades(light), prefs.second.shades(light));
        };
        let main = Shades {
            ink: hex(own.ink),
            fill: hex(own.fill),
            on_fill: hex(own.on_fill),
            key: hex(own.fill),
        };
        let second = Shades {
            ink: hex(own.second),
            fill: hex(own.second),
            on_fill: main.on_fill,
            // Ink this dark would only grey the light page, so its highlighter has a colour of its own.
            key: match self {
                Member::Notebook | Member::Corkboard => hex(own.glow[1]),
                _ => hex(own.second),
            },
        };
        (main, second)
    }

    /// The main and second colours the window draws with.
    pub fn shades(self, prefs: Prefs, light: bool) -> (Shades, Shades) {
        let pick = prefs.pick(self);
        let (main, second) = self.own(light);
        let chosen = |tint: Option<Tint>, own: Shades| {
            let picked = tint.map_or(own, |tint| tint.shades(light));
            if tint.is_none() || light || self != Member::Crystal {
                return picked;
            }
            // On clear dark glass more of the light comes through, so words need a paler colour.
            Shades {
                ink: super::over(picked.ink, Color::WHITE, 0.35),
                ..picked
            }
        };
        (chosen(pick.main, main), chosen(pick.second, second))
    }

    /// The two colours of the light. Lantern's are its chosen colours; a sister's own light has its own colours until
    /// one is picked. Hearth's embers both follow the main colour.
    pub fn glow(self, prefs: Prefs, light: bool) -> [Color; 2] {
        let pick = prefs.pick(self);
        let key = |tint: Option<Tint>| tint.map(|tint| tint.shades(light).key);
        let Some(own) = self.own_row(light) else {
            let (main, second) = self.shades(prefs, light);
            return [main.key, second.key];
        };
        let [first, last] = own.glow.map(hex);
        let last_pick = match self {
            Member::Hearth => key(pick.main),
            _ => key(pick.second),
        };
        [key(pick.main).unwrap_or(first), last_pick.unwrap_or(last)]
    }
}

/// Terminal colours in the order [`super::terminal`] reads them, around Lantern's sixteen.
pub(super) const fn dark_terminal(
    well: u32,
    text: u32,
    black: u32,
    quiet: u32,
    bright: u32,
) -> [u32; 18] {
    [
        well, text, black, 0xfc9c9c, 0x34d399, 0xf5b54a, 0x7fb0f5, 0xb7a2f2, 0x4fd1e0, text, quiet,
        0xfdb5b5, 0x6ee7b7, 0xfcd34d, 0xa5c8f8, 0xcdbdf6, 0x7fe0ea, bright,
    ]
}

pub(super) const fn light_terminal(well: u32, text: u32, quiet: u32, white: u32) -> [u32; 18] {
    [
        well, text, text, 0xa31f1f, 0x116329, 0x6b4300, 0x0a58c2, 0x7043a0, 0x17707a, white, quiet,
        0x8e1b1b, 0x0e5423, 0x5a3800, 0x084a9f, 0x5e3788, 0x125d66, white,
    ]
}

/// A sister's dark ground: the mockup's base, pane, popover and text; the rest follows from them.
pub(super) const fn night(
    base: u32,
    pane: u32,
    pop: u32,
    text: [u32; 3],
    [line, well, solid_chrome]: [u32; 3],
    err: u32,
    terminal: [u32; 18],
) -> Ground {
    Ground {
        base,
        chrome: (base, 0.35, solid_chrome),
        card: (pane, 0.74, pane),
        pop,
        well,
        text,
        line,
        wash: 0xffffff,
        hair: 0.07,
        hi: 0.10,
        raised: (0xffffff, 0.06),
        working: DARK.working,
        working_key: DARK.working_key,
        err,
        good: DARK.good,
        scrim: (base, 0.66),
        terminal,
    }
}

/// A sister's light ground; its washes and hairlines are its text colour.
pub(super) const fn day(
    base: u32,
    pane: u32,
    pop: u32,
    text: [u32; 3],
    [line, solid_chrome]: [u32; 2],
    err: u32,
    terminal: [u32; 18],
) -> Ground {
    Ground {
        base,
        chrome: (0xffffff, 0.42, solid_chrome),
        card: (pane, 0.72, pane),
        pop,
        well: pane,
        text,
        line,
        wash: text[0],
        hair: 0.10,
        hi: 0.80,
        raised: (text[0], 0.06),
        working: LIGHT.working,
        working_key: LIGHT.working_key,
        err,
        good: LIGHT.good,
        scrim: (text[0], 0.4),
        terminal,
    }
}

const HARBOR_DARK: Ground = night(
    0x080d16,
    0x131b29,
    0x182233,
    [0xe9eef6, 0xbecad9, 0x9ba9bb],
    [0x212632, 0x0c121d, 0x0e1420],
    0xff9e9e,
    dark_terminal(0x0c121d, 0xd8e0ec, 0x1c2534, 0x8a98aa, 0xf2f6fc),
);

const HARBOR_LIGHT: Ground = day(
    0xcfd9e4,
    0xedf2f7,
    0xf4f8fc,
    [0x101a28, 0x384759, 0x46566a],
    [0xbcc6d1, 0xe1e8ef],
    0xa01c2a,
    light_terminal(0xedf2f7, 0x182230, 0x384759, 0x50607a),
);

const HEARTH_DARK: Ground = night(
    0x120c09,
    0x221915,
    0x2a1f1a,
    [0xf4ece6, 0xd6c7bc, 0xb5a396],
    [0x2b2320, 0x17100d, 0x1a120f],
    0xff9088,
    dark_terminal(0x17100d, 0xe6dad2, 0x2b201b, 0xa3918a, 0xf8f2ee),
);

const HEARTH_LIGHT: Ground = day(
    0xe0d2c6,
    0xf6eee7,
    0xfbf5f0,
    [0x231610, 0x54423a, 0x604d43],
    [0xcdbfb3, 0xede3da],
    0xa11d16,
    light_terminal(0xf6eee7, 0x2a1c15, 0x54423a, 0x604d43),
);

const AURORA_DARK: Ground = night(
    0x0b0a14,
    0x1a1827,
    0x211f31,
    [0xefedf7, 0xcbc6dc, 0xa8a2be],
    [0x23222c, 0x100f1b, 0x131220],
    0xff9fb0,
    dark_terminal(0x100f1b, 0xded9ea, 0x262338, 0x948eaa, 0xf5f3fb),
);

const AURORA_LIGHT: Ground = day(
    0xdad6e8,
    0xf3f1fa,
    0xf9f7fd,
    [0x1a1628, 0x48415e, 0x554d6c],
    [0xc7c3d5, 0xe9e7f3],
    0xa01c42,
    light_terminal(0xf3f1fa, 0x221d33, 0x48415e, 0x554d6c),
);

const BLOSSOM_DARK: Ground = night(
    0x140b12,
    0x241722,
    0x2c1e29,
    [0xf6ecf2, 0xd9c6d2, 0xb8a2b0],
    [0x2d212a, 0x1a1017, 0x1c1219],
    0xff9088,
    dark_terminal(0x1a1017, 0xe9d9e3, 0x2e202a, 0xa58f9e, 0xfaf3f7),
);

const BLOSSOM_LIGHT: Ground = day(
    0xebdae2,
    0xfaf1f5,
    0xfdf7fa,
    [0x26121d, 0x573f4c, 0x624957],
    [0xd8c6cf, 0xf5e8ee],
    0xa11d16,
    light_terminal(0xfaf1f5, 0x2e1824, 0x573f4c, 0x624957),
);

const ECLIPSE_DARK: Ground = Ground {
    // Denser than the others: the ring behind it is the brightest light of the family.
    chrome: (0x0a0a0b, 0.62, 0x121213),
    card: (0x18181a, 0.86, 0x18181a),
    ..night(
        0x0a0a0b,
        0x18181a,
        0x202022,
        [0xf1f0ec, 0xc9c7c0, 0xaeaca4],
        [0x232325, 0x101011, 0x121213],
        0xff9c9c,
        dark_terminal(0x101011, 0xe2e1dc, 0x262628, 0x95938b, 0xf8f7f3),
    )
};

const ECLIPSE_LIGHT: Ground = day(
    0xdedcd6,
    0xf6f5f1,
    0xfbfaf7,
    [0x191815, 0x45433c, 0x504e46],
    [0xcbc9c2, 0xebe9e4],
    0xa31f1f,
    light_terminal(0xf6f5f1, 0x22211d, 0x45433c, 0x504e46),
);
