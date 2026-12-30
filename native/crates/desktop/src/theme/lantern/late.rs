//! The grounds of the family's later sisters, and the code colours they bring with them.

use super::family::{dark_terminal, day, light_terminal, night};
use super::{hex, Ground, Member};
use iced::Color;

/// The colours of code in a query, for a sister that has her own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Code {
    pub keyword: Color,
    pub kind: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
}

impl Member {
    /// This sister's own code colours; nothing for a sister that uses the shared ones.
    pub fn code(self, light: bool) -> Option<Code> {
        let row = match (self, light) {
            (Member::Reef, false) => [0xf0a184, 0x8cc4ea, 0xa8dba0, 0xe8c77a, 0x739390],
            (Member::Reef, true) => [0xb0492a, 0x2a6a9c, 0x2d783c, 0x886310, 0x576f6c],
            (Member::Dusk, false) => [0xc0b1ee, 0xe3a6c4, 0xf0b089, 0xe8cf8c, 0x8d89a2],
            (Member::Dusk, true) => [0x5a40a6, 0x9c3f74, 0xa44c22, 0x7d5c0a, 0x68637c],
            (Member::Glacier, false) => [0xafd9f0, 0xe6a3c6, 0xa9dcc6, 0xc3b8f0, 0x818f9d],
            (Member::Glacier, true) => [0x17608a, 0x9c3a70, 0x17755a, 0x5a4aa8, 0x5b6a77],
            (Member::Fold, false) => [0xc6a7f2, 0x92cad7, 0xa5d6b5, 0xe6a4ce, 0xa99eb5],
            (Member::Fold, true) => [0x684297, 0x205e70, 0x2d6346, 0x913d71, 0x61576c],
            _ => return None,
        };
        let [keyword, kind, string, number, comment] = row.map(hex);
        Some(Code {
            keyword,
            kind,
            string,
            number,
            comment,
        })
    }
}

pub(super) const REEF_DARK: Ground = night(
    0x0b1516,
    0x111e20,
    0x18282a,
    [0xdcebe8, 0xb2c7c3, 0x90aaa5],
    [0x24383a, 0x081011, 0x0d191a],
    0xf58f88,
    [
        0x081011, 0xdcebe8, 0x18282a, 0xef8a80, 0x7fd49a, 0xe3c46e, 0x7fb6e6, 0xd99ad0, 0x62d0cf,
        0xdcebe8, 0x739390, 0xf3aba4, 0xa3e0b6, 0xebd597, 0xa3caed, 0xe4b6dd, 0x8edddc, 0xeef5f4,
    ],
);

pub(super) const REEF_LIGHT: Ground = Ground {
    well: 0xe6eeeb,
    ..day(
        0xeef4f2,
        0xf7faf9,
        0xfbfdfc,
        [0x12292a, 0x344c4b, 0x47605d],
        [0xcfdcd8, 0xf5f9f7],
        0xa32a25,
        [
            0xe6eeeb, 0x12292a, 0x12292a, 0xa32a25, 0x23783f, 0x86650c, 0x2a66a8, 0x94458c,
            0x0c7480, 0x47605d, 0x344c4b, 0x9a2e28, 0x1e6736, 0x73570a, 0x245890, 0x7f3b78,
            0x0a646e, 0x47605d,
        ],
    )
};

pub(super) const DUSK_DARK: Ground = night(
    0x14131a,
    0x1b1a23,
    0x24232e,
    [0xe6e3ee, 0xc6c2d3, 0xaaa6ba],
    [0x33313f, 0x0f0e14, 0x17161e],
    0xf08a8a,
    [
        0x0f0e14, 0xe6e3ee, 0x24232e, 0xf08a8a, 0x92cfa8, 0xe6c97c, 0x93b4ee, 0xd9a3df, 0x86cfd6,
        0xe6e3ee, 0x8d89a2, 0xf4abab, 0xb1dcc0, 0xedd8a1, 0xb1c9f3, 0xe4bde8, 0xa8dce1, 0xf2f1f6,
    ],
);

pub(super) const DUSK_LIGHT: Ground = Ground {
    well: 0xe8e5ef,
    ..day(
        0xf1eff5,
        0xf8f7fb,
        0xfcfbfe,
        [0x211d30, 0x423d55, 0x524d66],
        [0xd5d1e0, 0xf7f6f9],
        0x9f2733,
        [
            0xe8e5ef, 0x211d30, 0x211d30, 0x9f2733, 0x237449, 0x7f5f0a, 0x3558b0, 0x8a3f96,
            0x17707c, 0x524d66, 0x423d55, 0x992c37, 0x1e643f, 0x6d5209, 0x2e4c97, 0x773681,
            0x14606b, 0x524d66,
        ],
    )
};

pub(super) const GLACIER_DARK: Ground = night(
    0x10151a,
    0x171d24,
    0x1f2730,
    [0xe2eaf1, 0xbfcad5, 0xa3b0bd],
    [0x2d3742, 0x0b1014, 0x13181e],
    0xf08a84,
    [
        0x0b1014, 0xe2eaf1, 0x1f2730, 0xf08a84, 0x88d2b0, 0xe4c880, 0x8fbdf0, 0xdca6d6, 0x8fd6e4,
        0xe2eaf1, 0x818f9d, 0xf4aba6, 0xa9dfc6, 0xecd7a4, 0xaecff4, 0xe6bfe1, 0xaee1ec, 0xf0f4f8,
    ],
);

pub(super) const GLACIER_LIGHT: Ground = Ground {
    well: 0xe4eaef,
    ..day(
        0xeef2f5,
        0xf7f9fb,
        0xfbfdfe,
        [0x14212c, 0x36444f, 0x45535f],
        [0xcfd8e0, 0xf5f7f9],
        0x9f2a25,
        [
            0xe4eaef, 0x14212c, 0x14212c, 0x9f2a25, 0x1f7648, 0x7f600a, 0x2a5fb0, 0x8c3f8c,
            0x0f7284, 0x45535f, 0x36444f, 0x9a2e28, 0x1b653e, 0x6d5309, 0x245297, 0x783678,
            0x0d6272, 0x45535f,
        ],
    )
};

pub(super) const FOLD_DARK: Ground = night(
    0x19171c,
    0x211f25,
    0x2c2931,
    [0xf2eff5, 0xd2cbda, 0xb6aec0],
    [0x403b47, 0x131215, 0x1c1a20],
    0xf7959e,
    [
        0x131215, 0xf2eff5, 0x2c2931, 0xf995a0, 0x9cd1ae, 0xe0c787, 0xaeb8ee, 0xd9a5e4, 0x96ced9,
        0xf2eff5, 0xa99eb5, 0xfbb3bb, 0xb8dec5, 0xe9d7a9, 0xc5ccf3, 0xe4beec, 0xb3dce4, 0xf8f7fa,
    ],
);

pub(super) const FOLD_LIGHT: Ground = Ground {
    well: 0xedeaf1,
    ..day(
        0xf4f2f6,
        0xf9f8fb,
        0xfdfcfe,
        [0x26222c, 0x4b4356, 0x60566d],
        [0xd9d3df, 0xf9f7fa],
        0xa02a3e,
        [
            0xedeaf1, 0x26222c, 0x26222c, 0xa92c44, 0x356347, 0x805412, 0x494f96, 0x7b418e,
            0x245f73, 0x60566d, 0x4b4356, 0x91263a, 0x2e553d, 0x6e480f, 0x3f4481, 0x6a387a,
            0x1f5263, 0x60566d,
        ],
    )
};

/// Clear glass: the layers are thin and white, so the colour behind shows through; menus stay solid.
pub(super) const CRYSTAL_DARK: Ground = Ground {
    chrome: (0xffffff, 0.04, 0x12161f),
    card: (0xffffff, 0.06, 0x181c27),
    hair: 0.12,
    hi: 0.24,
    working: 0xf8c56a,
    working_key: 0xf8c56a,
    good: 0x5fe0b0,
    ..night(
        0x0a0d15,
        0x181c27,
        0x222735,
        [0xf6f7fb, 0xd9dce8, 0xc6cad9],
        [0x2c3140, 0x0d1018, 0x12161f],
        0xffb8b8,
        dark_terminal(0x0d1018, 0xe6e8f0, 0x262b39, 0x969cb0, 0xf8f9fd),
    )
};

pub(super) const CRYSTAL_LIGHT: Ground = Ground {
    chrome: (0xffffff, 0.40, 0xeef1f9),
    card: (0xffffff, 0.58, 0xf5f7fc),
    hair: 0.10,
    hi: 1.0,
    ..day(
        0xe4e9f5,
        0xf5f7fc,
        0xfbfcff,
        [0x12172a, 0x353c54, 0x444b63],
        [0xc9d0e0, 0xeef1f9],
        0x961824,
        light_terminal(0xf5f7fc, 0x1a2036, 0x353c54, 0x4a516a),
    )
};

/// Paper: panes are solid sheets, and the bars and the sidebar are the bare page with its rules.
pub(super) const NOTEBOOK_DARK: Ground = Ground {
    chrome: (0x14151d, 0.0, 0x14151d),
    card: (0x191b25, 1.0, 0x191b25),
    hair: 0.09,
    hi: 0.0,
    working: 0xf0c469,
    working_key: 0xf0c469,
    good: 0x7edba6,
    ..night(
        0x14151d,
        0x191b25,
        0x222533,
        [0xeef0fb, 0xc3c7dc, 0xa0a5bf],
        [0x272b3d, 0x101119, 0x14151d],
        0xff9e9e,
        dark_terminal(0x101119, 0xeef0fb, 0x272b3d, 0xa0a5bf, 0xf8f9ff),
    )
};

pub(super) const NOTEBOOK_LIGHT: Ground = Ground {
    chrome: (0xf6f7fb, 0.0, 0xf6f7fb),
    card: (0xfdfdff, 1.0, 0xfdfdff),
    well: 0xf3f4fa,
    hair: 0.10,
    hi: 0.0,
    good: 0x1d6b3c,
    ..day(
        0xf6f7fb,
        0xfdfdff,
        0xffffff,
        [0x17182b, 0x43465f, 0x5b5f7a],
        [0xc9cfe2, 0xf6f7fb],
        0xa01c2a,
        light_terminal(0xfbfbfe, 0x17182b, 0x43465f, 0x5b5f7a),
    )
};

/// Slate: a pane is only a line of chalk round the board itself.
pub(super) const CHALKBOARD_DARK: Ground = Ground {
    chrome: (0x1f2d28, 0.0, 0x1f2d28),
    card: (0x1f2d28, 1.0, 0x1f2d28),
    hair: 0.14,
    hi: 0.0,
    working: 0xffe48f,
    working_key: 0xffe48f,
    good: 0xa9e6b0,
    ..night(
        0x1f2d28,
        0x1f2d28,
        0x293a33,
        [0xf4f2e8, 0xdcdccd, 0xbfc6b8],
        [0x4d6056, 0x1c2924, 0x1f2d28],
        0xffa9a4,
        dark_terminal(0x1f2d28, 0xf4f2e8, 0x364940, 0xbfc6b8, 0xffffff),
    )
};

pub(super) const CHALKBOARD_LIGHT: Ground = Ground {
    chrome: (0xfafbfb, 0.0, 0xfafbfb),
    card: (0xfafbfb, 1.0, 0xfafbfb),
    well: 0xf2f5f7,
    hair: 0.12,
    hi: 0.0,
    good: 0x0f6b3a,
    ..day(
        0xfafbfb,
        0xfafbfb,
        0xffffff,
        [0x1c2126, 0x434b54, 0x59626c],
        [0xd3d9de, 0xfafbfb],
        0xb3261a,
        light_terminal(0xfafbfb, 0x1c2126, 0x434b54, 0x59626c),
    )
};

/// Cork: the base is the colour of the sheets, as words only ever stand on those.
pub(super) const CORKBOARD_DARK: Ground = Ground {
    chrome: (0x2a2622, 0.0, 0x2a2622),
    card: (0x2a2622, 1.0, 0x2a2622),
    hair: 0.10,
    hi: 0.0,
    working: 0xf1cd76,
    working_key: 0xf1cd76,
    good: 0x93dda6,
    ..night(
        0x2a2622,
        0x2a2622,
        0x38332d,
        [0xf6efe2, 0xd6cbb9, 0xb9ac98],
        [0x4a4238, 0x24201c, 0x2a2622],
        0xffa79d,
        dark_terminal(0x2a2622, 0xf6efe2, 0x38332d, 0xb9ac98, 0xfffaf0),
    )
};

pub(super) const CORKBOARD_LIGHT: Ground = Ground {
    chrome: (0xfffdf7, 0.0, 0xfffdf7),
    card: (0xfffdf7, 1.0, 0xfffdf7),
    well: 0xf7f3e9,
    hair: 0.11,
    hi: 0.0,
    good: 0x20683a,
    ..day(
        0xfffdf7,
        0xfffdf7,
        0xffffff,
        [0x241c14, 0x4d4236, 0x5f5345],
        [0xe2dac9, 0xfffdf7],
        0xa1271c,
        light_terminal(0xfffdf7, 0x241c14, 0x4d4236, 0x5f5345),
    )
};
