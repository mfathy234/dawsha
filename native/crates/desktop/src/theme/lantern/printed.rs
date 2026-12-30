//! The grounds of Front page and Pixel, the two themes without a round corner.

use super::family::{day, night};
use super::Ground;

/// The night edition: pale ink on near black.
pub(super) const FRONTPAGE_DARK: Ground = Ground {
    chrome: (0x181612, 0.0, 0x181612),
    card: (0x181612, 1.0, 0x181612),
    hair: 0.20,
    hi: 0.0,
    working: 0xe8c66e,
    working_key: 0xe8c66e,
    good: 0x93d3a4,
    ..night(
        0x181612,
        0x181612,
        0x100f0c,
        [0xece5d3, 0xcdc5b2, 0xaaa391],
        [0x3a3730, 0x100f0c, 0x181612],
        0xf29486,
        [
            0x100f0c, 0xece5d3, 0x2a2720, 0xf29486, 0x93d3a4, 0xe8c66e, 0x93bdf0, 0xdcaae0,
            0x8fd8d6, 0xece5d3, 0xaaa391, 0xf7b2a7, 0xb2e0be, 0xf0d691, 0xb3d0f5, 0xe6c3e9,
            0xaee4e2, 0xf8f3e6,
        ],
    )
};

/// Newsprint: ink on paper.
pub(super) const FRONTPAGE_LIGHT: Ground = Ground {
    chrome: (0xf0eadb, 0.0, 0xf0eadb),
    card: (0xf0eadb, 1.0, 0xf0eadb),
    well: 0xf7f2e6,
    hair: 0.22,
    hi: 0.0,
    working: 0x6b4b00,
    working_key: 0x6b4b00,
    good: 0x1c6239,
    ..day(
        0xf0eadb,
        0xf0eadb,
        0xf7f2e6,
        [0x1b1916, 0x3d3932, 0x57524a],
        [0xc9c1b0, 0xf0eadb],
        0x9c1f17,
        [
            0xf7f2e6, 0x1b1916, 0x1b1916, 0x9c1f17, 0x1c6239, 0x6b4b00, 0x1c4a86, 0x6a2c6e,
            0x135a60, 0x57524a, 0x59544b, 0x861a13, 0x175230, 0x5a3f00, 0x173e71, 0x59255d,
            0x104c51, 0x3d3932,
        ],
    )
};

/// A console in a dark room.
pub(super) const PIXEL_DARK: Ground = Ground {
    chrome: (0x262248, 0.0, 0x262248),
    card: (0x262248, 1.0, 0x262248),
    hair: 0.13,
    hi: 0.0,
    working: 0xffd166,
    working_key: 0xffd166,
    good: 0x7be0a3,
    ..night(
        0x1b1832,
        0x262248,
        0x262248,
        [0xf4eed9, 0xd3cceb, 0xb1a9d3],
        [0x4a4384, 0x131022, 0x262248],
        0xff8f9c,
        [
            0x131022, 0xf4eed9, 0x2d2850, 0xff9aa5, 0x7be0a3, 0xffd166, 0x8fd2ff, 0xd2bfff,
            0x7fe3e0, 0xf4eed9, 0xaea6d2, 0xffb8c0, 0xa2ebbf, 0xffe09a, 0xb4e1ff, 0xe1d5ff,
            0xa6edeb, 0xfffbee,
        ],
    )
};

/// The green screen of a pocket console.
pub(super) const PIXEL_LIGHT: Ground = Ground {
    chrome: (0xdbe5b6, 0.0, 0xdbe5b6),
    card: (0xe6edc6, 1.0, 0xe6edc6),
    well: 0xeef3d8,
    hair: 0.16,
    hi: 0.0,
    working: 0x5e4700,
    working_key: 0x5e4700,
    good: 0x1f5a2c,
    ..day(
        0xc3d19a,
        0xe6edc6,
        0xe6edc6,
        [0x16241a, 0x2a3f2d, 0x39523b],
        [0x8ea66a, 0xdbe5b6],
        0x8c2f1b,
        [
            0xeef3d8, 0x16241a, 0x16241a, 0x8c2f1b, 0x1f5a2c, 0x5e4700, 0x27467a, 0x5b3a7a,
            0x17585e, 0x39523b, 0x47604a, 0x772717, 0x1a4c25, 0x4e3b00, 0x203b67, 0x4c3066,
            0x134a4f, 0x2a3f2d,
        ],
    )
};
