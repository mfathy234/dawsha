//! Exact resolved UI and terminal tokens for each Dawsha 1 theme.

use super::{hex, hexa, Palette, TerminalPalette};
use crate::settings::Theme;

fn terminal(colors: [u32; 21]) -> TerminalPalette {
    let c = colors.map(hex);
    TerminalPalette {
        background: c[0],
        foreground: c[1],
        cursor: c[2],
        cursor_accent: c[3],
        selection: c[4],
        black: c[5],
        red: c[6],
        green: c[7],
        yellow: c[8],
        blue: c[9],
        magenta: c[10],
        cyan: c[11],
        white: c[12],
        bright_black: c[13],
        bright_red: c[14],
        bright_green: c[15],
        bright_yellow: c[16],
        bright_blue: c[17],
        bright_magenta: c[18],
        bright_cyan: c[19],
        bright_white: c[20],
    }
}

pub(super) fn base(theme: Theme) -> Palette {
    let (
        bg,
        chrome,
        surface,
        raised,
        pop,
        well,
        line,
        text,
        text2,
        text3,
        accent,
        on_accent,
        working,
        err,
        needs,
        term_fg,
        terminal_data,
    ) = match theme {
        Theme::Lantern
        | Theme::LanternLight
        | Theme::Harbor
        | Theme::HarborLight
        | Theme::Hearth
        | Theme::HearthLight
        | Theme::Aurora
        | Theme::AuroraLight
        | Theme::Blossom
        | Theme::BlossomLight
        | Theme::Eclipse
        | Theme::EclipseLight
        | Theme::Reef
        | Theme::ReefLight
        | Theme::Dusk
        | Theme::DuskLight
        | Theme::Glacier
        | Theme::GlacierLight
        | Theme::Fold
        | Theme::FoldLight
        | Theme::Crystal
        | Theme::CrystalLight
        | Theme::Notebook
        | Theme::NotebookLight
        | Theme::Chalkboard
        | Theme::ChalkboardLight
        | Theme::Corkboard
        | Theme::CorkboardLight
        | Theme::Frontpage
        | Theme::FrontpageLight
        | Theme::Pixel
        | Theme::PixelLight => {
            return super::lantern::palette(theme, super::lantern::Prefs::default(), false)
        }
        Theme::GridDark => (
            0x07090c,
            0x0f1217,
            0x161a22,
            0x1d222c,
            0x252b37,
            0x0d1015,
            0x232833,
            0xd6dae3,
            0x8a93a6,
            0x8a93a6,
            0x34d399,
            0x06281c,
            0xf5b54a,
            0xf87171,
            0xf08a3c,
            0xd6dae3,
            [
                0x0d1015, 0xd6dae3, 0x34d399, 0x0d1015, 0x2b3a4f, 0x232833, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xd6dae3, 0x5b6478, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::DawshaCards => (
            0x0c0e13,
            0x11141a,
            0x181c24,
            0x222731,
            0x2b313d,
            0x14171e,
            0x232a36,
            0xd4d9e2,
            0x9ba4b6,
            0x6e778a,
            0x34d399,
            0x06281c,
            0xf5b54a,
            0xf87171,
            0xf08a3c,
            0xd4d9e2,
            [
                0x14171e, 0xd4d9e2, 0x34d399, 0x14171e, 0x2b3a4f, 0x232833, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xd6dae3, 0x5b6475, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::GraphiteCards => (
            0x090909,
            0x121212,
            0x1b1b1b,
            0x2b2b2b,
            0x363636,
            0x171717,
            0x2d2d2d,
            0xe6e6e6,
            0xa3a3a3,
            0xa3a3a3,
            0x3ddc97,
            0x062a1b,
            0xf2b44c,
            0xf47272,
            0xf08a3c,
            0xe6e6e6,
            [
                0x171717, 0xe6e6e6, 0x3ddc97, 0x171717, 0x3a3a3a, 0x232833, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xd6dae3, 0x5b6475, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::DawshaDaylight => (
            0xe2e6e4,
            0xedf0ee,
            0xffffff,
            0xffffff,
            0xffffff,
            0xf6f8f7,
            0xd3d9d6,
            0x16201b,
            0x56625c,
            0x56625c,
            0x087049,
            0xffffff,
            0x8a5a00,
            0xb42323,
            0xc2620a,
            0x1b2027,
            [
                0xf6f8f7, 0x1b2027, 0x0a8f62, 0xf6f8f7, 0xbfe3d3, 0x1b2027, 0xc4262e, 0x116329,
                0x6b4300, 0x0a58c2, 0x7a3fc4, 0x17707a, 0x46505c, 0x1a212b, 0xa40e26, 0x0f6b3a,
                0x7a4d00, 0x1a6fd6, 0x8f4fe0, 0x1b7c83, 0x566377,
            ],
        ),
        Theme::DawshaDaylightDark => (
            0xe2e6e4,
            0xedf0ee,
            0xffffff,
            0xffffff,
            0xffffff,
            0xf6f8f7,
            0xd3d9d6,
            0x16201b,
            0x56625c,
            0x56625c,
            0x087049,
            0xffffff,
            0x8a5a00,
            0xb42323,
            0xc2620a,
            0xd9dee8,
            [
                0x16191f, 0xd9dee8, 0x34d399, 0x16191f, 0x2b3a4f, 0x232833, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xd6dae3, 0x5b6475, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::Midnight => (
            0x0d1423,
            0x121c30,
            0x182539,
            0x203450,
            0x29405f,
            0x0a101d,
            0x293956,
            0xe4eaf5,
            0xa3b1c8,
            0xa3b1c8,
            0x74b6ff,
            0x061a33,
            0xf5b54a,
            0xff8f8f,
            0xf08a3c,
            0xdbe4f3,
            [
                0x0a101d, 0xdbe4f3, 0x74b6ff, 0x0a101d, 0x27415f, 0x293956, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xdbe4f3, 0x8e9cb5, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::Graphite => (
            0x191919,
            0x202020,
            0x262626,
            0x313131,
            0x3a3a3a,
            0x121212,
            0x3c3c3c,
            0xe6e6e6,
            0xb0b0b0,
            0x9a9a9a,
            0x34d399,
            0x04261b,
            0xf5b54a,
            0xff8f8f,
            0xf08a3c,
            0xdcdcdc,
            [
                0x121212, 0xdcdcdc, 0x34d399, 0x121212, 0x33423b, 0x3c3c3c, 0xf87171, 0x34d399,
                0xf5b54a, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xdcdcdc, 0x9a9a9a, 0xfca5a5, 0x6ee7b7,
                0xfcd34d, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf3f4f6,
            ],
        ),
        Theme::SlatePaper => (
            0x14171b,
            0x1b1f24,
            0x252a31,
            0x30363e,
            0x2c3239,
            0x1e2227,
            0x3b424c,
            0xdadfe5,
            0xa4aeba,
            0x98a2ae,
            0x45c28d,
            0x07140e,
            0xe0aa52,
            0xf07d72,
            0xf29c5a,
            0xdadfe5,
            [
                0x1e2227, 0xdadfe5, 0x45c28d, 0x1e2227, 0x37465a, 0x68707b, 0xe77c74, 0x6cc592,
                0xd8b565, 0x7eabe6, 0xc595df, 0x5fc3c9, 0xc2c9d1, 0x8892a0, 0xf5a19a, 0x93dbb0,
                0xecd08c, 0xa6c7f2, 0xdab6ee, 0x8fdbe0, 0xeef1f5,
            ],
        ),
        Theme::Carbon => (
            0x1c2a2c,
            0x2a3335,
            0x2c3b3c,
            0x34433c,
            0x34424a,
            0x1a3139,
            0x476064,
            0xebf1eb,
            0xb2c4c3,
            0x9eb3b2,
            0x76d6a3,
            0x132d25,
            0xe6c972,
            0xff9090,
            0xffab70,
            0xebf1eb,
            [
                0x1a3139, 0xebf1eb, 0x76d6a3, 0x1a3139, 0x42595e, 0x778887, 0xf27f80, 0x7bc58b,
                0xd5b55d, 0x7eaded, 0xcb91cf, 0x60c3c7, 0xcbd8d4, 0x9aacab, 0xffaaa0, 0xa0e6aa,
                0xf2d783, 0xa9cfff, 0xeab5ef, 0x8be5e6, 0xebf1eb,
            ],
        ),
        Theme::Linden => (
            0xb5c2b5,
            0xc1cfbd,
            0xd2dfcd,
            0xb6cbaa,
            0xdbe5d3,
            0xc5d6cb,
            0x91a591,
            0x13201a,
            0x364b42,
            0x415045,
            0x00603e,
            0xdbe5d3,
            0x714e00,
            0x992632,
            0x903c0a,
            0x13201a,
            [
                0xc5d6cb, 0x13201a, 0x00603e, 0xc5d6cb, 0x94bca4, 0x101e19, 0x76182b, 0x16512d,
                0x554600, 0x1d4088, 0x76216d, 0x004e56, 0x515952, 0x44544b, 0xa61327, 0x00602f,
                0x705100, 0x1549be, 0x9b118c, 0x005f68, 0x62695c,
            ],
        ),
        Theme::Fog => (
            0xadb7c1,
            0xb8c1ca,
            0xc5cdd5,
            0xd3d9df,
            0xcfd6dc,
            0xbcc5cd,
            0x95a1ac,
            0x0e141a,
            0x2a343e,
            0x303b46,
            0x005c3c,
            0xffffff,
            0x6b4500,
            0x9a1a1a,
            0x7f3e00,
            0x0e141a,
            [
                0xbcc5cd, 0x0e141a, 0x005c3c, 0xbcc5cd, 0x9db4c9, 0x0e141a, 0x811a1a, 0x124d25,
                0x564000, 0x194184, 0x6c2474, 0x004a52, 0x37424d, 0x303b46, 0x972020, 0x165b2c,
                0x654c00, 0x1e4d9b, 0x7f2b89, 0x005963, 0x596570,
            ],
        ),
        Theme::Stone => (
            0xc9c5bc,
            0xd4d0c8,
            0xe0ddd5,
            0xe9e6df,
            0xe6e3dc,
            0xd8d4cc,
            0xb2ada2,
            0x1c1a16,
            0x48443c,
            0x524d45,
            0x006657,
            0xffffff,
            0x7d5000,
            0xa8261d,
            0x8e4700,
            0x1c1a16,
            [
                0xd8d4cc, 0x1c1a16, 0x006657, 0xd8d4cc, 0xbfc6ad, 0x1c1a16, 0x91241d, 0x305717,
                0x644a00, 0x244d88, 0x7e3069, 0x00594c, 0x524d45, 0x4e4a42, 0xa62b22, 0x37641b,
                0x755600, 0x295a9f, 0x903778, 0x006759, 0x767167,
            ],
        ),
        Theme::Rain => (
            0xa8b6c4,
            0xb9bed2,
            0xc4cfe0,
            0xa9bde0,
            0xcdd6e9,
            0xb7c8d9,
            0x8296af,
            0x091221,
            0x37435b,
            0x3f465a,
            0x005941,
            0xcdd6e9,
            0x684900,
            0x932138,
            0x853600,
            0x091221,
            [
                0xb7c8d9, 0x091221, 0x005941, 0xb7c8d9, 0x8faaca, 0x091221, 0x76182b, 0x16512d,
                0x554600, 0x1d4088, 0x76216d, 0x004e56, 0x50596a, 0x414b60, 0xa00b21, 0x005a26,
                0x644d00, 0x1042b6, 0x900482, 0x005862, 0x626878,
            ],
        ),
    };
    let terminal = terminal(terminal_data);
    Palette {
        bg: hex(bg),
        chrome: hex(chrome),
        surface: hex(surface),
        raised: hex(raised),
        pop: hex(pop),
        well: hex(well),
        text: hex(text),
        done: hex(if theme == Theme::DawshaCards {
            0x86c5a8
        } else {
            accent
        }),
        text2: hex(text2),
        text3: hex(text3),
        line: hex(line),
        line2: hexa(line, 0.22),
        accent: hex(accent),
        on_accent: hex(on_accent),
        working: hex(working),
        err: hex(err),
        needs: hex(needs),
        scrim: hexa(0x05070a, if theme.is_light() { 0.40 } else { 0.76 }),
        selection: terminal.selection,
        term_fg: hex(term_fg),
        terminal,
        lantern: None,
    }
}
