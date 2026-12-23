//! Encodes key presses into the byte sequences an xterm-compatible terminal expects.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Encodes a key and its modifiers into the byte sequence expected by xterm-compatible terminals.
pub fn encode_key(key: Key, mods: Mods) -> Vec<u8> {
    let m = 1 + u32::from(mods.shift) + 2 * u32::from(mods.alt) + 4 * u32::from(mods.ctrl);

    match key {
        Key::Char(c) => encode_char(c, &mods),
        Key::Enter => encode_special(0x0d, mods.alt || (mods.shift && !mods.ctrl)),
        Key::Backspace => encode_special(0x7f, mods.alt),
        Key::Escape => encode_special(0x1b, mods.alt),
        Key::Tab => {
            if mods.shift {
                vec![0x1b, 0x5b, 0x5a]
            } else {
                vec![0x09]
            }
        }
        Key::Up => encode_arrow('A', m),
        Key::Down => encode_arrow('B', m),
        Key::Left => encode_arrow('D', m),
        Key::Right => encode_arrow('C', m),
        Key::Home => encode_arrow('H', m),
        Key::End => encode_arrow('F', m),
        Key::PageUp => encode_nav(5, m),
        Key::PageDown => encode_nav(6, m),
        Key::Insert => encode_nav(2, m),
        Key::Delete => encode_nav(3, m),
        Key::F(f) => encode_func(f),
    }
}

fn encode_char(c: char, mods: &Mods) -> Vec<u8> {
    let bytes = if mods.ctrl {
        match c {
            'a'..='z' | 'A'..='Z' => {
                let lower = c.to_ascii_lowercase();
                vec![(lower as u8) - b'a' + 1]
            }
            '[' => vec![0x1b],
            '\\' => vec![0x1c],
            ']' => vec![0x1d],
            ' ' | '@' => vec![0],
            _ => c.to_string().into_bytes(),
        }
    } else {
        c.to_string().into_bytes()
    };

    if mods.alt {
        let mut out = vec![0x1b];
        out.extend_from_slice(&bytes);
        out
    } else {
        bytes
    }
}

fn encode_special(code: u8, alt: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if alt {
        out.push(0x1b);
    }
    out.push(code);
    out
}

/// `ESC [ letter`, or `ESC [ 1 ; m letter` with a modifier (numbers are written as ASCII digits).
fn encode_arrow(letter: char, m: u32) -> Vec<u8> {
    if m == 1 {
        format!("\x1b[{letter}").into_bytes()
    } else {
        format!("\x1b[1;{m}{letter}").into_bytes()
    }
}

/// `ESC [ n ~`, or `ESC [ n ; m ~` with a modifier.
fn encode_nav(n: u8, m: u32) -> Vec<u8> {
    if m == 1 {
        format!("\x1b[{n}~").into_bytes()
    } else {
        format!("\x1b[{n};{m}~").into_bytes()
    }
}

fn encode_func(f: u8) -> Vec<u8> {
    match f {
        1..=4 => vec![0x1b, b'O', b"PQRS"[usize::from(f - 1)]],
        5..=12 => {
            let n = [15, 17, 18, 19, 20, 21, 23, 24][usize::from(f - 5)];
            format!("\x1b[{n}~").into_bytes()
        }
        _ => Vec::new(),
    }
}
