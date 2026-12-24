//! Terminal text colors and attributes as compact runs per row.

/// A text or background colour: the theme's default, a palette index, or an exact colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl Color {
    /// Converts the color to its `u32` representation.
    pub fn to_u32(self) -> u32 {
        match self {
            Color::Default => 0,
            Color::Indexed(n) => 0x0100_0000 | u32::from(n),
            Color::Rgb(r, g, b) => {
                0x0200_0000 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
            }
        }
    }

    /// Converts a `u32` value back into a `Color`.
    pub fn from_u32(v: u32) -> Option<Color> {
        let top = (v >> 24) & 0xff;
        match top {
            0 => {
                if v == 0 {
                    Some(Color::Default)
                } else {
                    None
                }
            }
            1 => {
                // Check bits 8..24 (the two middle bytes).
                // This corresponds to the range [8, 24), i.e., bits 8 through 23.
                if (v & 0x00FFFF00) != 0 {
                    None
                } else {
                    let n = u8::try_from(v & 0xff).unwrap_or(0);
                    Some(Color::Indexed(n))
                }
            }
            2 => {
                let r = u8::try_from((v >> 16) & 0xff).unwrap_or(0);
                let g = u8::try_from((v >> 8) & 0xff).unwrap_or(0);
                let b = u8::try_from(v & 0xff).unwrap_or(0);
                Some(Color::Rgb(r, g, b))
            }
            _ => None,
        }
    }
}

/// Attribute bits of [`Look::flags`].
pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;
pub const INVERSE: u8 = 8;
pub const DIM: u8 = 16;
pub const STRIKE: u8 = 32;

/// How a character looks: colours and attribute bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub fg: Color,
    pub bg: Color,
    pub flags: u8,
}

/// `len` consecutive characters (not bytes) that share one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub len: u16,
    pub look: Look,
}

/// Merges consecutive identical looks into runs, splitting any run exceeding `u16::MAX`.
/// Trailing characters with a default look are dropped.
pub fn runs_from_looks(looks: &[Look]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut iter = looks.iter();

    let first = match iter.next() {
        Some(&l) => l,
        None => return runs,
    };

    let mut current_look = first;
    let mut current_len = 1u32;

    for &look in iter {
        if look == current_look {
            current_len += 1;
        } else {
            push_run(&mut runs, current_look, current_len);
            current_look = look;
            current_len = 1;
        }
    }
    push_run(&mut runs, current_look, current_len);

    while let Some(last) = runs.last() {
        if last.look == Look::default() {
            runs.pop();
        } else {
            break;
        }
    }
    runs
}

fn push_run(runs: &mut Vec<Run>, look: Look, len: u32) {
    if len == 0 {
        return;
    }
    let mut remaining = len;
    let max_u16 = u32::from(u16::MAX);
    while remaining > 0 {
        let chunk = remaining.min(max_u16);
        runs.push(Run {
            len: u16::try_from(chunk).unwrap_or(u16::MAX),
            look,
        });
        remaining -= chunk;
    }
}

/// Returns the look of the character at the given index.
pub fn look_at(runs: &[Run], index: usize) -> Look {
    let mut current_pos = 0;
    for run in runs {
        let run_len = usize::from(run.len);
        if index < current_pos + run_len {
            return run.look;
        }
        current_pos += run_len;
    }
    Look::default()
}

/// Returns true if every run in the slice has a default look.
pub fn is_plain(runs: &[Run]) -> bool {
    runs.iter().all(|r| r.look == Look::default())
}
