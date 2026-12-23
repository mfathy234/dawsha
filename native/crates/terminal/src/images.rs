//! Inline images in terminal output: sixel and iTerm (`OSC 1337 ; File=`). All of it is untrusted output, so every
//! size is capped before anything is allocated, and nothing here touches a file or an address.

use dawsha_core::message::{Picture, IMAGE_BYTE_LIMIT};
use std::sync::Arc;

/// The most pixels one image may have, and the longest side.
pub const PIXEL_LIMIT: u64 = 4_000_000;
pub const SIDE_LIMIT: u32 = 4096;
const BASE64_LIMIT: usize = IMAGE_BYTE_LIMIT / 3 * 4 + 1024;
const PREFIX: &[u8] = b"1337;File=";
/// Pixel writes one sixel image may cost; overprinting a row again and again stops here.
const PAINT_BUDGET: u64 = PIXEL_LIMIT * 8;

/// What the cells of the terminal measure, so an image can be given a size.
#[derive(Debug, Clone, Copy)]
pub struct Cells {
    pub width: u16,
    pub height: u16,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Default)]
enum State {
    #[default]
    Ground,
    Escape,
    DcsParams(u8),
    OscPrefix(usize),
    Sixel(Vec<u8>),
    Iterm(Vec<u8>),
    /// Inside an oversized sequence: read to its end and keep nothing.
    Skip,
}

/// Finds complete image sequences in PTY output, however the reads split them.
#[derive(Default)]
pub struct Scanner {
    state: State,
    closing: bool,
}

/// One sequence's data, before its size is known.
pub enum Raw {
    Sixel(Vec<u8>),
    Iterm(Vec<u8>),
}

impl Scanner {
    /// Each found image with the index in `bytes` just after its last byte.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(usize, Raw)> {
        let mut found = Vec::new();
        for (index, &byte) in bytes.iter().enumerate() {
            if let Some(raw) = self.byte(byte) {
                found.push((index + 1, raw));
            }
        }
        found
    }

    fn byte(&mut self, byte: u8) -> Option<Raw> {
        if self.closing {
            self.closing = false;
            if byte == b'\\' {
                return match std::mem::take(&mut self.state) {
                    State::Sixel(data) => Some(Raw::Sixel(data)),
                    State::Iterm(data) => Some(Raw::Iterm(data)),
                    _ => None,
                };
            }
            // Another escape abandons the sequence and starts its own.
            self.state = State::Escape;
        }
        let state = std::mem::take(&mut self.state);
        self.state = match state {
            State::Ground if byte == 0x1b => State::Escape,
            State::Ground => State::Ground,
            State::Escape => match byte {
                b'P' => State::DcsParams(0),
                b']' => State::OscPrefix(0),
                0x1b => State::Escape,
                _ => State::Ground,
            },
            State::DcsParams(length) => match byte {
                b'q' => State::Sixel(Vec::new()),
                b'0'..=b'9' | b';' if length < 32 => State::DcsParams(length + 1),
                0x1b => State::Escape,
                _ => State::Ground,
            },
            State::OscPrefix(at) => {
                if PREFIX.get(at) != Some(&byte) {
                    if byte == 0x1b {
                        State::Escape
                    } else {
                        State::Ground
                    }
                } else if at + 1 == PREFIX.len() {
                    State::Iterm(Vec::new())
                } else {
                    State::OscPrefix(at + 1)
                }
            }
            State::Sixel(data) => match byte {
                0x1b => {
                    self.closing = true;
                    State::Sixel(data)
                }
                0x18 | 0x1a => State::Ground,
                _ => keep(data, byte, IMAGE_BYTE_LIMIT).map_or(State::Skip, State::Sixel),
            },
            State::Iterm(data) => match byte {
                0x07 => return Some(Raw::Iterm(data)),
                0x1b => {
                    self.closing = true;
                    State::Iterm(data)
                }
                0x18 | 0x1a => State::Ground,
                _ => keep(data, byte, BASE64_LIMIT).map_or(State::Skip, State::Iterm),
            },
            State::Skip => match byte {
                0x07 | 0x18 | 0x1a => State::Ground,
                0x1b => {
                    self.closing = true;
                    State::Skip
                }
                _ => State::Skip,
            },
        };
        None
    }
}

fn keep(mut data: Vec<u8>, byte: u8, limit: usize) -> Option<Vec<u8>> {
    (data.len() < limit).then(|| {
        data.push(byte);
        data
    })
}

fn allowed(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= SIDE_LIMIT
        && height <= SIDE_LIMIT
        && u64::from(width) * u64::from(height) <= PIXEL_LIMIT
}

/// Checks a found image against the limits and gives it the size it is drawn at; None drops it.
pub fn place(raw: Raw, cells: Cells) -> Option<Picture> {
    let widest = u32::from(cells.width) * u32::from(cells.cols);
    let (sixel, data, width, height) = match raw {
        Raw::Sixel(data) => {
            let (width, height) = sixel_size(&data)?;
            (true, data, width, height)
        }
        Raw::Iterm(data) => {
            let split = data.iter().position(|&b| b == b':')?;
            let args = std::str::from_utf8(data.get(..split)?).ok()?;
            let arg = |name: &str| {
                args.split(';')
                    .filter_map(|pair| pair.split_once('='))
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value)
            };
            // Without `inline=1` the sequence asks for a download, which is never done.
            if arg("inline") != Some("1") {
                return None;
            }
            let file = decode_base64(data.get(split + 1..)?)?;
            let (real_w, real_h) = file_size(&file)?;
            if !allowed(real_w, real_h) || file.len() > IMAGE_BYTE_LIMIT {
                return None;
            }
            let wanted_w = length(arg("width"), cells.width, cells.cols);
            let wanted_h = length(arg("height"), cells.height, cells.rows);
            let stretch = arg("preserveAspectRatio") == Some("0");
            let (w, h) = sized((real_w, real_h), wanted_w, wanted_h, stretch);
            (false, file, w, h)
        }
    };
    if widest == 0 || width == 0 || height == 0 {
        return None;
    }
    let (width, height) = if width > widest {
        let height = u64::from(height) * u64::from(widest) / u64::from(width);
        (widest, u32::try_from(height).unwrap_or(SIDE_LIMIT).max(1))
    } else {
        (width, height)
    };
    Some(Picture {
        sixel,
        width: u16::try_from(width.min(SIDE_LIMIT)).ok()?,
        height: u16::try_from(height.min(SIDE_LIMIT)).ok()?,
        data: Arc::new(data),
    })
}

/// An iTerm width or height: cells, `Npx`, `N%` of the terminal, or `auto`.
fn length(value: Option<&str>, cell: u16, count: u16) -> Option<u32> {
    let value = value?;
    let number = |text: &str| text.parse::<u32>().ok().map(|n| n.min(SIDE_LIMIT));
    let cell = u32::from(cell);
    let pixels = if let Some(px) = value.strip_suffix("px") {
        number(px)?
    } else if let Some(percent) = value.strip_suffix('%') {
        number(percent)?.min(100) * cell * u32::from(count) / 100
    } else {
        number(value)?.saturating_mul(cell)
    };
    (pixels > 0).then(|| pixels.min(SIDE_LIMIT))
}

fn sized(real: (u32, u32), width: Option<u32>, height: Option<u32>, stretch: bool) -> (u32, u32) {
    let scale = |a: u32, b: u32, c: u32| {
        u32::try_from(u64::from(a) * u64::from(b) / u64::from(c.max(1)))
            .unwrap_or(SIDE_LIMIT)
            .clamp(1, SIDE_LIMIT)
    };
    match (width, height) {
        (None, None) => real,
        (Some(w), None) => (w, scale(real.1, w, real.0)),
        (None, Some(h)) => (scale(real.0, h, real.1), h),
        (Some(w), Some(h)) if stretch => (w, h),
        (Some(w), Some(h)) => {
            let tall = scale(real.1, w, real.0);
            if tall <= h {
                (w, tall)
            } else {
                (scale(real.0, h, real.1), h)
            }
        }
    }
}

/// The pixel size named in a PNG, GIF or JPEG file's header.
pub fn file_size(file: &[u8]) -> Option<(u32, u32)> {
    let be16 = |at: usize| -> Option<u32> {
        Some(u32::from(u16::from_be_bytes(
            file.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    if file.starts_with(b"\x89PNG\r\n\x1a\n") {
        let be32 = |at: usize| -> Option<u32> {
            Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?))
        };
        return Some((be32(16)?, be32(20)?));
    }
    if file.starts_with(b"GIF87a") || file.starts_with(b"GIF89a") {
        let le16 = |at: usize| -> Option<u32> {
            Some(u32::from(u16::from_le_bytes(
                file.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        return Some((le16(6)?, le16(8)?));
    }
    if !file.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2;
    while at + 4 <= file.len() {
        if *file.get(at)? != 0xff {
            return None;
        }
        let marker = *file.get(at + 1)?;
        if marker == 0xff {
            at += 1;
            continue;
        }
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return Some((be16(at + 7)?, be16(at + 5)?));
        }
        at += 2 + be16(at + 2)? as usize;
    }
    None
}

fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &byte in input {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        buffer = buffer << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

enum Sixel<'a> {
    Raster(&'a [u32]),
    Colour(&'a [u32]),
    Data { bits: u8, count: u32 },
    Return,
    Line,
}

/// Walks sixel data. False when a number or the data is outside the released limits.
fn walk(data: &[u8], mut step: impl FnMut(Sixel<'_>) -> bool) -> bool {
    let mut at = 0;
    let mut repeat = 1;
    let numbers = |at: &mut usize| -> Option<([u32; 5], usize)> {
        let start = *at;
        let (mut values, mut count) = ([0u32; 5], 0usize);
        while let Some(&b) = data.get(*at) {
            match b {
                b'0'..=b'9' => {
                    let slot = values.get_mut(count)?;
                    *slot = slot.saturating_mul(10).saturating_add(u32::from(b - b'0'));
                }
                b';' => count += 1,
                _ => break,
            }
            *at += 1;
            if *at - start > 63 {
                return None;
            }
        }
        let found = if *at == start { 0 } else { count + 1 };
        (found <= 5).then_some((values, found))
    };
    while let Some(&byte) = data.get(at) {
        at += 1;
        let ok = match byte {
            b'"' | b'!' | b'#' => {
                let Some((values, count)) = numbers(&mut at) else {
                    return false;
                };
                let values = values.get(..count).unwrap_or_default();
                match byte {
                    b'!' if count != 1 || values[0] > SIDE_LIMIT => false,
                    b'!' => {
                        repeat = values[0].max(1);
                        true
                    }
                    b'"' if count > 4 || values.iter().any(|&v| v > SIDE_LIMIT) => false,
                    b'"' => step(Sixel::Raster(values)),
                    _ => step(Sixel::Colour(values)),
                }
            }
            b'?'..=b'~' => {
                let count = std::mem::replace(&mut repeat, 1);
                step(Sixel::Data {
                    bits: byte - b'?',
                    count,
                })
            }
            b'$' => step(Sixel::Return),
            b'-' => step(Sixel::Line),
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// The size of a sixel image: what it declares, else how far it paints.
pub fn sixel_size(data: &[u8]) -> Option<(u32, u32)> {
    let (mut x, mut widest, mut top, mut bottom) = (0u32, 0u32, 0u32, 0u32);
    let mut declared = None;
    let ok = walk(data, |item| {
        match item {
            Sixel::Raster(values) => {
                if let [_, _, w, h] = values {
                    if u64::from(*w) * u64::from(*h) > PIXEL_LIMIT {
                        return false;
                    }
                    declared = (*w > 0 && *h > 0).then_some((*w, *h));
                }
            }
            Sixel::Data { bits, count } => {
                x = x.saturating_add(count);
                widest = widest.max(x);
                if bits != 0 {
                    bottom = bottom.max(top + 8 - bits.leading_zeros());
                }
            }
            Sixel::Return => x = 0,
            Sixel::Line => {
                x = 0;
                top += 6;
            }
            Sixel::Colour(_) => {}
        }
        x <= SIDE_LIMIT && top + 6 <= SIDE_LIMIT + 6
    });
    let (w, h) = declared.unwrap_or((widest, bottom.min(SIDE_LIMIT)));
    (ok && allowed(w, h)).then_some((w, h))
}

const PALETTE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [51, 51, 204],
    [204, 36, 36],
    [51, 204, 51],
    [204, 51, 204],
    [51, 204, 204],
    [204, 204, 51],
    [120, 120, 120],
    [69, 69, 69],
    [87, 87, 153],
    [153, 69, 69],
    [87, 153, 87],
    [153, 87, 153],
    [87, 153, 153],
    [153, 153, 87],
    [204, 204, 204],
];
const REGISTERS: usize = 1024;

/// The sixel image as RGBA rows, unpainted pixels clear. None when it breaks a limit.
pub fn decode_sixel(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height) = sixel_size(data)?;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    let mut palette = vec![[0u8; 3]; REGISTERS];
    palette[..PALETTE.len()].copy_from_slice(&PALETTE);
    let (mut x, mut top, mut colour, mut budget) = (0u32, 0u32, 0usize, PAINT_BUDGET);
    let ok = walk(data, |item| {
        match item {
            Sixel::Colour(values) => {
                colour = values.first().map_or(0, |&v| v as usize % REGISTERS);
                if let [_, space, a, b, c] = values {
                    palette[colour] = if *space == 1 {
                        hls(*a, *b, *c)
                    } else {
                        [percent(*a), percent(*b), percent(*c)]
                    };
                }
            }
            Sixel::Data { bits, count } => {
                let end = x.saturating_add(count).min(width);
                if bits != 0 {
                    let cost = u64::from(end.saturating_sub(x)) * u64::from(bits.count_ones());
                    let Some(left) = budget.checked_sub(cost) else {
                        return false;
                    };
                    budget = left;
                    let [r, g, b] = palette[colour];
                    for bit in (0..6).filter(|bit| bits & (1 << bit) != 0) {
                        let y = top + bit;
                        if y >= height {
                            break;
                        }
                        let row = y as usize * width as usize * 4;
                        let span = row + x.min(end) as usize * 4..row + end as usize * 4;
                        for pixel in rgba[span].chunks_exact_mut(4) {
                            pixel.copy_from_slice(&[r, g, b, 255]);
                        }
                    }
                }
                x = x.saturating_add(count).min(SIDE_LIMIT);
            }
            Sixel::Return => x = 0,
            Sixel::Line => {
                x = 0;
                top = top.saturating_add(6);
            }
            Sixel::Raster(_) => {}
        }
        true
    });
    ok.then_some((width, height, rgba))
}

fn percent(value: u32) -> u8 {
    (value.min(100) * 255 / 100) as u8
}

/// DEC's hue circle starts at blue.
fn hls(hue: u32, lightness: u32, saturation: u32) -> [u8; 3] {
    let h = ((hue.min(360) + 240) % 360) as f32 / 60.0;
    let l = lightness.min(100) as f32 / 100.0;
    let s = saturation.min(100) as f32 / 100.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r, g, b].map(|v| ((v + m) * 255.0).clamp(0.0, 255.0) as u8)
}
