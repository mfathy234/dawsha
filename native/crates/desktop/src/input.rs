//! Converts window keyboard events into terminal bytes.

use dawsha_terminal::keys::{encode_key, Key, Mods};
use iced::keyboard::{key::Named, Event, Key as IcedKey, Location};

/// The event as the person meant it. With Num Lock on, the window library names a numpad digit after the key's
/// other half (1 is End, 0 is Insert) and keeps the digit itself only in `modified_key`.
pub fn meant(event: Event) -> Event {
    match event {
        Event::KeyPressed {
            key: IcedKey::Named(_),
            modified_key: IcedKey::Character(typed),
            physical_key,
            location: Location::Numpad,
            modifiers,
            text,
            repeat,
        } => Event::KeyPressed {
            key: IcedKey::Character(typed.clone()),
            modified_key: IcedKey::Character(typed),
            physical_key,
            location: Location::Numpad,
            modifiers,
            text,
            repeat,
        },
        other => other,
    }
}

/// Ctrl+V, Ctrl+Shift+V or Shift+Insert: paste the clipboard instead of sending the key.
pub fn is_paste(event: &Event) -> bool {
    let Event::KeyPressed { key, modifiers, .. } = event else {
        return false;
    };
    match key {
        IcedKey::Character(c) => modifiers.control() && c.eq_ignore_ascii_case("v"),
        IcedKey::Named(Named::Insert) => modifiers.shift() && !modifiers.control(),
        _ => false,
    }
}

/// Bytes to send to the focused session for one keyboard event, if any.
pub fn bytes_for(event: &Event) -> Option<Vec<u8>> {
    let Event::KeyPressed {
        key,
        modifiers,
        text,
        ..
    } = event
    else {
        return None;
    };
    #[cfg(target_os = "macos")]
    if modifiers.logo() {
        return None;
    }
    let mods = Mods {
        ctrl: modifiers.control(),
        alt: modifiers.alt(),
        shift: modifiers.shift(),
    };
    let named = match key {
        IcedKey::Named(n) => named_key(*n),
        _ => None,
    };
    if let Some(k) = named {
        return Some(encode_key(k, mods)).filter(|b| !b.is_empty());
    }
    if mods.ctrl || mods.alt {
        if let IcedKey::Character(c) = key {
            let ch = c.chars().next()?;
            return Some(encode_key(Key::Char(ch), mods));
        }
    }
    text.as_ref()
        .map(|t| t.as_bytes().to_vec())
        .filter(|b| !b.is_empty() && b[0] >= 0x20)
}

fn named_key(n: Named) -> Option<Key> {
    Some(match n {
        Named::Enter => Key::Enter,
        Named::Backspace => Key::Backspace,
        Named::Tab => Key::Tab,
        Named::Escape => Key::Escape,
        Named::ArrowUp => Key::Up,
        Named::ArrowDown => Key::Down,
        Named::ArrowLeft => Key::Left,
        Named::ArrowRight => Key::Right,
        Named::Home => Key::Home,
        Named::End => Key::End,
        Named::PageUp => Key::PageUp,
        Named::PageDown => Key::PageDown,
        Named::Insert => Key::Insert,
        Named::Delete => Key::Delete,
        Named::Space => Key::Char(' '),
        Named::F1 => Key::F(1),
        Named::F2 => Key::F(2),
        Named::F3 => Key::F(3),
        Named::F4 => Key::F(4),
        Named::F5 => Key::F(5),
        Named::F6 => Key::F(6),
        Named::F7 => Key::F(7),
        Named::F8 => Key::F(8),
        Named::F9 => Key::F(9),
        Named::F10 => Key::F(10),
        Named::F11 => Key::F(11),
        Named::F12 => Key::F(12),
        _ => return None,
    })
}
