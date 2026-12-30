//! The sign of a project in its room, as a company hangs one where it works: the project's icon laid out of small
//! blocks, or its letters.

use super::blocks::Size;
use super::looks::Mason;

/// How many dots a picture is wide and high.
const DOTS: usize = 26;
/// How many a sign with letters is.
const LETTER_DOTS: usize = 15;
/// How wide and high a sign on the wall is, and one over a door.
const WALL: f32 = 16.0;
const DOOR: f32 = 13.0;
/// The most letters of a name that fit on a wall.
const NAME: usize = 13;
const FRAME: u32 = 0x2b_2622;
const WHITE: u32 = 0xff_ffff;

/// The dots of a sign, row by row from the top; none is the plate behind them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Sign {
    dots: Vec<Option<u32>>,
    side: usize,
    plate: u32,
}

/// The rows of the letters A to Z and the digits 0 to 9, five dots wide, the left one the highest bit.
const LETTERS: [[u8; 7]; 36] = [
    [14, 17, 17, 31, 17, 17, 17],
    [30, 17, 17, 30, 17, 17, 30],
    [14, 17, 16, 16, 16, 17, 14],
    [30, 17, 17, 17, 17, 17, 30],
    [31, 16, 16, 30, 16, 16, 31],
    [31, 16, 16, 30, 16, 16, 16],
    [14, 17, 16, 23, 17, 17, 15],
    [17, 17, 17, 31, 17, 17, 17],
    [14, 4, 4, 4, 4, 4, 14],
    [7, 2, 2, 2, 2, 18, 12],
    [17, 18, 20, 24, 20, 18, 17],
    [16, 16, 16, 16, 16, 16, 31],
    [17, 27, 21, 21, 17, 17, 17],
    [17, 25, 21, 19, 17, 17, 17],
    [14, 17, 17, 17, 17, 17, 14],
    [30, 17, 17, 30, 16, 16, 16],
    [14, 17, 17, 17, 21, 18, 13],
    [30, 17, 17, 30, 20, 18, 17],
    [15, 16, 16, 14, 1, 1, 30],
    [31, 4, 4, 4, 4, 4, 4],
    [17, 17, 17, 17, 17, 17, 14],
    [17, 17, 17, 17, 17, 10, 4],
    [17, 17, 17, 21, 21, 27, 17],
    [17, 17, 10, 4, 10, 17, 17],
    [17, 17, 10, 4, 4, 4, 4],
    [31, 1, 2, 4, 8, 16, 31],
    [14, 17, 19, 21, 25, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 6, 8, 16, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
];

fn letter(c: char) -> Option<&'static [u8; 7]> {
    let c = u8::try_from(c.to_ascii_uppercase()).ok()?;
    let at = match c {
        b'A'..=b'Z' => c - b'A',
        b'0'..=b'9' => c - b'0' + 26,
        _ => return None,
    };
    LETTERS.get(usize::from(at))
}

/// The colour of a part of a picture; none where it is mostly see-through. Near colours become one, so that they
/// make long blocks.
fn blended<'a>(pixels: impl Iterator<Item = &'a image::Rgba<u8>>) -> Option<u32> {
    let (mut sum, mut solid, mut count) = ([0u32; 3], 0u32, 0u32);
    for pixel in pixels {
        let alpha = u32::from(pixel.0[3]);
        for (part, value) in sum.iter_mut().zip(pixel.0) {
            *part += u32::from(value) * alpha;
        }
        solid += alpha;
        count += 1;
    }
    if count == 0 || solid < count * 110 {
        return None;
    }
    Some(sum.iter().fold(0, |color, part| {
        let value = ((part / solid + 4) / 8 * 8).min(255);
        color << 8 | value
    }))
}

impl Sign {
    /// The sign of `picture`, which stands on a white plate where `clear` says it has no ground of its own.
    pub fn picture(picture: &image::RgbaImage, clear: bool) -> Self {
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let longest = width.max(height).max(1);
        let (left, top) = ((longest - width) / 2, (longest - height) / 2);
        let reach = |dot: usize| {
            let from = dot * longest / DOTS;
            from..((dot + 1) * longest / DOTS).max(from + 1)
        };
        let dot = |at: usize| {
            let (across, down) = (reach(at % DOTS), reach(at / DOTS));
            let spots = down.flat_map(|y| across.clone().map(move |x| (x, y)));
            blended(spots.filter_map(|(x, y)| {
                let (x, y) = (x.checked_sub(left)?, y.checked_sub(top)?);
                picture.get_pixel_checked(x as u32, y as u32)
            }))
        };
        Self {
            dots: (0..DOTS * DOTS).map(dot).collect(),
            side: DOTS,
            plate: if clear { 0xf4_f4f2 } else { FRAME },
        }
    }

    /// Up to two letters in white on `color`, or a ring when the name has none of these letters.
    pub fn letters(words: &str, color: u32) -> Self {
        let shown: Vec<_> = words.chars().filter_map(letter).take(2).collect();
        let wide = (shown.len() * 6).saturating_sub(1);
        let (left, top) = ((LETTER_DOTS - wide) / 2, (LETTER_DOTS - 7) / 2);
        let dot = |at: usize| {
            if shown.is_empty() {
                let middle = LETTER_DOTS / 2;
                let away =
                    (at % LETTER_DOTS).abs_diff(middle) + (at / LETTER_DOTS).abs_diff(middle);
                return (3..=4).contains(&away).then_some(WHITE);
            }
            let x = (at % LETTER_DOTS).checked_sub(left)?;
            let rows = shown.get(x / 6)?;
            let row = rows.get((at / LETTER_DOTS).checked_sub(top)?)?;
            (x % 6 < 5 && row >> (4 - x % 6) & 1 == 1).then_some(WHITE)
        };
        Self {
            dots: (0..LETTER_DOTS * LETTER_DOTS).map(dot).collect(),
            side: LETTER_DOTS,
            plate: color,
        }
    }

    /// On the back wall, its left side at `x`, `deep` before the wall.
    pub fn on_the_wall(&self, m: &mut Mason, (x, deep): (f32, f32), day: bool) {
        // Without a gap behind it.
        m.b(
            [x - 0.8, 14.2, -0.1, WALL + 1.6, WALL + 1.6, deep + 0.1],
            FRAME,
        );
        self.lay(m, [x, 15.0, deep], WALL, day);
    }

    /// Hung large and without a frame, the lower left corner at `corner`.
    pub fn large(&self, m: &mut Mason, corner: [f32; 3], size: f32, day: bool) {
        self.lay(m, corner, size, day);
    }

    /// A name in blocks, its middle at `middle` and each dot `dot` wide. Nothing when it cannot be written in these
    /// letters or is too long for the wall.
    pub fn name(m: &mut Mason, words: &str, [middle, y, z]: [f32; 3], dot: f32, color: u32) {
        let words = words.replace(['-', '_', '.'], " ");
        let words = words.trim();
        let count = words.chars().count();
        let plain = words.chars().all(|c| c == ' ' || letter(c).is_some());
        if count == 0 || count > NAME || !plain {
            return;
        }
        let left = middle - (count * 6 - 1) as f32 * dot / 2.0;
        for (at, rows) in words.chars().map(letter).enumerate() {
            let Some(rows) = rows else {
                continue;
            };
            for (down, row) in rows.iter().enumerate() {
                let up = y + (6 - down) as f32 * dot;
                let bits: [bool; 5] = std::array::from_fn(|i| (*row >> (4 - i)) & 1 == 1);
                let mut from = 0;
                for run in bits.chunk_by(|a, b| a == b) {
                    if run[0] {
                        let x = left + (at * 6 + from) as f32 * dot;
                        m.b([x, up, z, run.len() as f32 * dot, dot, 0.3], color);
                    }
                    from += run.len();
                }
            }
        }
    }

    /// Over the door in the wall between the corridor and a lower room, to be read from both sides. `middle` is the
    /// middle of the door, and `higher` is how much more room it leaves for a head.
    pub fn over_the_door(
        &self,
        m: &mut Mason,
        [middle, higher, z]: [f32; 3],
        frame: u32,
        day: bool,
    ) {
        let (left, up) = (middle - DOOR / 2.0, 24.6 + higher);
        m.b([middle - 13.0, up + 13.6, z - 0.8, 26.0, 1.2, 1.6], frame);
        m.b(
            [left - 0.7, up - 0.7, z - 0.5, DOOR + 1.4, 14.4, 1.0],
            frame,
        );
        self.lay(m, [left, up, z + 0.5], DOOR, day);
        m.at(
            [middle, up, z - 0.5],
            [std::f32::consts::PI, 0.0, 0.0],
            |m| {
                self.lay(m, [-DOOR / 2.0, 0.0, 0.0], DOOR, day);
            },
        );
    }

    /// Its plate and dots, `size` wide and high, with the lower left corner at `corner`. By night it is lit.
    fn lay(&self, m: &mut Mason, [x, y, z]: [f32; 3], size: f32, day: bool) {
        if self.side == 0 {
            return;
        }
        let mut put = |block: Size, color: u32| {
            if day {
                m.tp(block, color, [1.0, 1.0]);
            } else {
                m.lit(block, color);
            }
        };
        put([x, y, z, size, size, 0.3], self.plate);
        let dot = size / self.side as f32;
        for (down, row) in self.dots.chunks(self.side).enumerate() {
            let up = y + size - (down + 1) as f32 * dot;
            let mut from = 0;
            for run in row.chunk_by(|a, b| a == b) {
                if let Some(color) = run[0] {
                    let left = x + from as f32 * dot;
                    put([left, up, z + 0.3, run.len() as f32 * dot, dot, 0.3], color);
                }
                from += run.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_shows_the_picture_and_never_more_blocks_than_dots() {
        let red = image::Rgba([200, 16, 16, 255]);
        let mut picture = image::RgbaImage::new(64, 32);
        for (x, _, pixel) in picture.enumerate_pixels_mut() {
            if x < 32 {
                *pixel = red;
            }
        }
        let sign = Sign::picture(&picture, true);
        let middle = &sign.dots[DOTS * (DOTS / 2)..][..DOTS];
        assert!(middle[..DOTS / 2].iter().all(|dot| *dot == Some(0xc8_1010)));
        assert!(middle[DOTS / 2..].iter().all(Option::is_none));
        assert!(
            sign.dots[..DOTS].iter().all(Option::is_none),
            "wide, so free over it"
        );
        let mut m = Mason::new(&[]);
        sign.on_the_wall(&mut m, (0.0, 0.6), true);
        assert!(m.out.count() < 30);
        assert_eq!(Sign::letters("dw", 1).dots.iter().flatten().count(), 36);
        let foreign = Sign::letters("\u{645}\u{634}", 1);
        assert!(foreign.dots.iter().any(Option::is_some), "never blank");
    }
}
