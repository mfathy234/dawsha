//! Converts window keyboard events into terminal bytes.

use dawsha_terminal::keys::{encode_key, Key, Mods};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Event, Key as IcedKey, Location, Modifiers};
use iced::widget::text_editor::{Binding, Content, KeyPress, Motion, Status};

/// The event as the person meant it. With Num Lock on, the window library names a numpad digit after the key's
/// other half (1 is End, 0 is Insert) and keeps the digit itself only in `modified_key`. On a Mac a letter of another
/// alphabet pressed with Command or Control is its Latin key, as in every Mac app.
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
        Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
            text,
            repeat,
        } if cfg!(target_os = "macos") && modifiers.control() => Event::KeyPressed {
            key: latin(&key, physical_key)
                .map_or(key, |latin| IcedKey::Character(latin.to_string().into())),
            modified_key,
            physical_key,
            location,
            modifiers,
            text,
            repeat,
        },
        other => other,
    }
}

/// The Latin character of a key on any alphabet; on a Mac its punctuation too.
pub fn latin(key: &IcedKey, physical: Physical) -> Option<char> {
    let known = key.to_latin(physical);
    if known.is_some() || !cfg!(target_os = "macos") || !matches!(key, IcedKey::Character(_)) {
        return known;
    }
    let Physical::Code(code) = physical else {
        return None;
    };
    Some(match code {
        Code::Comma => ',',
        Code::Period => '.',
        Code::Slash => '/',
        Code::Semicolon => ';',
        Code::Quote => '\'',
        Code::Backquote => '`',
        Code::Minus => '-',
        Code::Equal => '=',
        Code::BracketLeft => '[',
        Code::BracketRight => ']',
        Code::Backslash => '\\',
        _ => return None,
    })
}

/// Command with the delete key, which stands for Delete on a chosen row as in Finder. Mac laptops have no Delete key.
pub fn command_delete(key: &IcedKey, modifiers: Modifiers) -> bool {
    matches!(key, IcedKey::Named(Named::Backspace))
        && modifiers.macos_command()
        && !modifiers.alt()
        && !modifiers.shift()
}

/// What a press does in a text box. The library leaves out some keys every Mac text has: Option and Command with the
/// delete keys, and Command with the up and down arrows.
pub fn text_key<M>(content: &Content, press: KeyPress) -> Option<Binding<M>> {
    mac_text_key(content, &press).or_else(|| Binding::from_key_press(press))
}

fn mac_text_key<M>(content: &Content, press: &KeyPress) -> Option<Binding<M>> {
    if !cfg!(target_os = "macos") || !matches!(press.status, Status::Focused { .. }) {
        return None;
    }
    let (command, option) = (press.modifiers.logo(), press.modifiers.alt());
    let IcedKey::Named(named) = press.key else {
        return None;
    };
    let edge = match named {
        Named::ArrowUp => Motion::DocumentStart,
        Named::ArrowDown => Motion::DocumentEnd,
        Named::Backspace if command => Motion::Home,
        Named::Backspace => Motion::WordLeft,
        Named::Delete if command => Motion::End,
        Named::Delete => Motion::WordRight,
        _ => return None,
    };
    let removes = match named {
        Named::Backspace => Some(Binding::Backspace),
        Named::Delete => Some(Binding::Delete),
        _ => None,
    };
    match removes {
        Some(remove) if (command || option) && content.selection().is_none() => {
            Some(Binding::Sequence(vec![Binding::Select(edge), remove]))
        }
        None if command && press.modifiers.shift() => Some(Binding::Select(edge)),
        None if command => Some(Binding::Move(edge)),
        _ => None,
    }
}

/// The modifiers of the app's own shortcuts, as the window library reports them: Ctrl, or Command on a Mac.
pub const PRIMARY: Modifiers = if cfg!(target_os = "macos") {
    Modifiers::CTRL.union(Modifiers::LOGO)
} else {
    Modifiers::CTRL
};

/// On a Mac, a character pressed with the Control key itself. The app's shortcuts are Command's there, so this is the
/// shell's. Only Control+` stays the app's: macOS uses Command+` to change windows.
pub fn is_control_itself(key: &IcedKey, modifiers: Modifiers) -> bool {
    cfg!(target_os = "macos")
        && modifiers.control()
        && !modifiers.logo()
        && matches!(key, IcedKey::Character(c) if c != "`")
}

/// The event as the app's own keys see it: a press that is the shell's names no key.
pub fn for_app(event: &Event) -> Event {
    match event {
        Event::KeyPressed {
            key,
            physical_key,
            location,
            modifiers,
            repeat,
            ..
        } if is_control_itself(key, *modifiers) => Event::KeyPressed {
            key: IcedKey::Unidentified,
            modified_key: IcedKey::Unidentified,
            physical_key: *physical_key,
            location: *location,
            modifiers: *modifiers,
            text: None,
            repeat: *repeat,
        },
        other => other.clone(),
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

/// Keys that Mac terminals send in their own way: Option with an arrow moves a word and Command with one moves to the
/// line's end, for which the shells know no xterm code. Option also types the signs a layout keeps behind it, such as
/// @ on a German one; every other sign leaves Option as Meta.
#[cfg(target_os = "macos")]
fn mac_line_key(key: &IcedKey, modifiers: Modifiers, text: Option<&str>) -> Option<Vec<u8>> {
    if modifiers.logo() && !modifiers.alt() && !modifiers.shift() {
        return match key {
            IcedKey::Named(Named::ArrowLeft) => Some(vec![0x01]),
            IcedKey::Named(Named::ArrowRight) => Some(vec![0x05]),
            IcedKey::Named(Named::Backspace) => Some(vec![0x15]),
            _ => None,
        };
    }
    if !modifiers.alt() || modifiers.control() || modifiers.logo() {
        return None;
    }
    match key {
        IcedKey::Named(Named::ArrowLeft) if !modifiers.shift() => Some(b"\x1bb".to_vec()),
        IcedKey::Named(Named::ArrowRight) if !modifiers.shift() => Some(b"\x1bf".to_vec()),
        IcedKey::Character(plain) => text
            .filter(|typed| {
                matches!(typed.as_bytes(), [b'!'..=b'~']) && !typed.eq_ignore_ascii_case(plain)
            })
            .map(|typed| typed.as_bytes().to_vec()),
        _ => None,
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
    if let Some(bytes) = mac_line_key(key, *modifiers, text.as_deref()) {
        return Some(bytes);
    }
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
