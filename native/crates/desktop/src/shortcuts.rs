//! Keyboard shortcuts as text and as key presses: reading, printing, recording, saving overrides and
//! finding conflicts, as Dawsha 1 does them on Windows.

use iced::keyboard::{key, Key, Modifiers};
use serde_json::Value;
use std::collections::BTreeMap;

/// Your own keys by command id. An empty text means no shortcut; no entry keeps the default.
pub type Overrides = BTreeMap<String, String>;

/// The palette's key when the user never chose one.
pub const DEFAULT_PALETTE_SHORTCUT: &str = "Ctrl+K";
const MAX_OVERRIDES: usize = 400;
const MAX_ID_LENGTH: usize = 120;
const NAMED_KEYS: [&str; 11] = [
    "Enter",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Tab",
    "Space",
    "Home",
    "End",
    "PageUp",
    "PageDown",
];
const MODIFIER_KEYS: [&str; 7] = [
    "Control", "Shift", "Alt", "Meta", "AltGraph", "Super", "CapsLock",
];

/// A key with its modifiers. `ctrl` is the primary key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyBinding {
    /// A lower-case character, a named key or "F1" to "F12".
    pub key: String,
    /// Ctrl is held.
    pub ctrl: bool,
    /// Shift is held.
    pub shift: bool,
    /// Alt is held.
    pub alt: bool,
}

/// A key press in the words a web page uses, so both apps read it the same way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyPress {
    /// The key: a character or a name such as "Enter".
    pub key: String,
    /// Ctrl is held.
    pub ctrl: bool,
    /// Shift is held.
    pub shift: bool,
    /// Alt is held.
    pub alt: bool,
    /// A key no shortcut uses is held: the Windows key, or Control itself on a Mac.
    pub meta: bool,
}

fn function_key(raw: &str) -> Option<String> {
    let digits = raw.strip_prefix(['f', 'F'])?;
    let number: u8 = digits.parse().ok()?;
    ((1..=12).contains(&number) && !digits.starts_with('0')).then(|| format!("F{number}"))
}

fn normalize_key(raw: &str) -> Option<String> {
    let mut chars = raw.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let known = c.is_ascii_alphanumeric() || ".,/;'`=-[]\\".contains(c);
        return known.then(|| c.to_ascii_lowercase().to_string());
    }
    NAMED_KEYS
        .iter()
        .find(|name| name.eq_ignore_ascii_case(raw))
        .map(|name| (*name).to_string())
        .or_else(|| function_key(raw))
}

fn parse(text: &str, need_modifier: bool) -> Option<KeyBinding> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let raw = parts.pop().filter(|raw| !raw.is_empty())?;
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" | "meta" => ctrl = true,
            "shift" => shift = true,
            "alt" | "option" => alt = true,
            _ => return None,
        }
    }
    let key = normalize_key(raw)?;
    (!need_modifier || ctrl || alt).then_some(KeyBinding {
        key,
        ctrl,
        shift,
        alt,
    })
}

/// Reads "Ctrl+Shift+K". A user's shortcut needs Ctrl or Alt.
pub fn parse_shortcut(text: &str) -> Option<KeyBinding> {
    parse(text, true)
}

/// A shortcut written in this program, which may be a bare function key.
pub fn bind(text: &str) -> KeyBinding {
    parse(text, false).unwrap_or(KeyBinding {
        key: String::new(),
        ctrl: false,
        shift: false,
        alt: false,
    })
}

/// "Ctrl+Shift+K".
pub fn format_shortcut(binding: &KeyBinding) -> String {
    let key = if binding.key.chars().count() == 1 {
        binding.key.to_uppercase()
    } else {
        binding.key.clone()
    };
    let mut parts = Vec::new();
    if binding.ctrl {
        parts.push("Ctrl".to_string());
    }
    if binding.shift {
        parts.push("Shift".to_string());
    }
    if binding.alt {
        parts.push("Alt".to_string());
    }
    parts.push(key);
    parts.join("+")
}

/// Shortcuts as this system names them, for words on the screen. Saved shortcuts keep "Ctrl".
pub fn shown(text: &str) -> String {
    if cfg!(target_os = "macos") {
        mac_words(text)
    } else {
        text.to_string()
    }
}

/// The Mac's words for the shortcuts in `text`: Command acts as Ctrl. The app's fonts lack the Mac's key signs. Tab,
/// Space and ` stay on Control, because macOS keeps them with Command for itself.
pub fn mac_words(text: &str) -> String {
    let mut parts = text.split("Ctrl");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let mut key = part;
        while let Some(rest) = ["+", " ", "Shift", "Alt"]
            .iter()
            .find_map(|word| key.strip_prefix(word))
        {
            key = rest;
        }
        let control = ["Tab", "Space", "`"].iter().any(|own| key.starts_with(own));
        out.push_str(if control { "Ctrl" } else { "Cmd" });
        out.push_str(part);
    }
    out.replace("Alt+", "Option+").replace("Alt ", "Option ")
}

/// The key a press stands for: Shift+_ is the "-" key, a space is "Space", letters are lower case.
pub fn key_name(press: &KeyPress) -> String {
    match press.key.as_str() {
        " " => "Space".into(),
        "_" if press.shift => "-".into(),
        ">" if press.shift => ".".into(),
        key if key.chars().count() == 1 => key.to_lowercase(),
        key => key.into(),
    }
}

/// Whether `press` is `binding`, with exactly its modifiers.
pub fn matches_binding(press: &KeyPress, binding: &KeyBinding) -> bool {
    if press.ctrl != binding.ctrl
        || press.meta
        || press.shift != binding.shift
        || press.alt != binding.alt
    {
        return false;
    }
    key_name(press).eq_ignore_ascii_case(&binding.key)
}

fn named(named: key::Named) -> Option<&'static str> {
    use key::Named as N;
    Some(match named {
        N::Enter => "Enter",
        N::Tab => "Tab",
        N::Space => " ",
        N::Home => "Home",
        N::End => "End",
        N::ArrowLeft => "ArrowLeft",
        N::ArrowRight => "ArrowRight",
        N::ArrowUp => "ArrowUp",
        N::ArrowDown => "ArrowDown",
        N::Escape => "Escape",
        N::Backspace => "Backspace",
        N::Delete => "Delete",
        N::PageUp => "PageUp",
        N::PageDown => "PageDown",
        N::Control => "Control",
        N::Shift => "Shift",
        N::Alt => "Alt",
        N::AltGraph => "AltGraph",
        N::Meta => "Meta",
        N::Super => "Super",
        N::CapsLock => "CapsLock",
        N::F1 => "F1",
        N::F2 => "F2",
        N::F3 => "F3",
        N::F4 => "F4",
        N::F5 => "F5",
        N::F6 => "F6",
        N::F7 => "F7",
        N::F8 => "F8",
        N::F9 => "F9",
        N::F10 => "F10",
        N::F11 => "F11",
        N::F12 => "F12",
        _ => return None,
    })
}

/// The press iced reports. A letter typed on another alphabet counts as its Latin key. `key` is what the key gives
/// without modifiers, so Option shortcuts match on a Mac whatever letter Option makes.
pub fn key_press(key: &Key, physical: key::Physical, modifiers: Modifiers) -> Option<KeyPress> {
    let name = match key.as_ref() {
        Key::Named(value) => named(value)?.to_string(),
        Key::Character(text) if text.is_ascii() => text.to_string(),
        Key::Character(text) => crate::input::latin(key, physical)
            .map_or_else(|| text.to_string(), |latin| latin.to_string()),
        Key::Unidentified => return None,
    };
    Some(KeyPress {
        key: name,
        ctrl: modifiers.control(),
        shift: modifiers.shift(),
        alt: modifiers.alt(),
        meta: if cfg!(target_os = "macos") {
            crate::input::is_control_itself(key, modifiers)
        } else {
            modifiers.logo()
        },
    })
}

/// The saved form of a binding.
pub fn serialize_shortcut(binding: &KeyBinding) -> String {
    format_shortcut(binding)
}

/// The saved overrides that can be read: at most 400, ids up to 120 characters.
pub fn sanitize_keybindings(raw: &Value) -> Overrides {
    let mut out = Overrides::new();
    let Some(entries) = raw.as_object() else {
        return out;
    };
    for (id, value) in entries {
        if out.len() >= MAX_OVERRIDES {
            break;
        }
        let Some(value) = value.as_str() else {
            continue;
        };
        if id.is_empty() || id.chars().count() > MAX_ID_LENGTH {
            continue;
        }
        if value.trim().is_empty() {
            out.insert(id.clone(), String::new());
        } else if let Some(binding) = parse_shortcut(value) {
            out.insert(id.clone(), serialize_shortcut(&binding));
        }
    }
    out
}

/// What one press means while a shortcut is being recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// Only modifiers so far.
    Waiting,
    /// A bare Escape.
    Cancel,
    /// Not usable, with the reason.
    Invalid(&'static str),
    /// The shortcut.
    Binding(KeyBinding),
}

/// Reads a press while recording.
pub fn record_combo(press: &KeyPress) -> Recorded {
    if MODIFIER_KEYS.contains(&press.key.as_str()) {
        return Recorded::Waiting;
    }
    let bare = !press.ctrl && !press.alt && !press.meta && !press.shift;
    if press.key == "Escape" && bare {
        return Recorded::Cancel;
    }
    if press.meta || (!press.ctrl && !press.alt) {
        return Recorded::Invalid("Use Ctrl or Alt with a key.");
    }
    let accent = matches!(key_name(press).as_str(), "e" | "i" | "n" | "u" | "`");
    if cfg!(target_os = "macos") && !press.ctrl && !press.shift && accent {
        return Recorded::Invalid("macOS types accents with this key. Add Ctrl.");
    }
    match normalize_key(&key_name(press)) {
        Some(key) => Recorded::Binding(KeyBinding {
            key,
            ctrl: press.ctrl,
            shift: press.shift,
            alt: press.alt,
        }),
        None => Recorded::Invalid(
            "That key cannot be used. Try a letter, a number, an arrow or an F key.",
        ),
    }
}

/// The keys a command answers to now: the user's own, none when removed, or the defaults.
pub fn effective_keys(defaults: &[KeyBinding], saved: Option<&str>) -> Vec<KeyBinding> {
    match saved {
        None => defaults.to_vec(),
        Some(text) => parse_shortcut(text).into_iter().collect(),
    }
}

/// The text to save for a command's key, or None when it is the key the command already has.
pub fn override_for(defaults: &[KeyBinding], binding: &KeyBinding) -> Option<String> {
    (defaults != std::slice::from_ref(binding)).then(|| serialize_shortcut(binding))
}

/// A command as conflict checks see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingOwner {
    /// The command's id.
    pub id: String,
    /// The command's title.
    pub title: String,
    /// The keys it answers to.
    pub keys: Vec<KeyBinding>,
    /// Its keys count only in the Sessions layouts.
    pub scope_grid: bool,
    /// Its keys count only in some places.
    pub key_when: bool,
}

/// A key the window handles itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReservedKey {
    /// What it does.
    pub title: String,
    /// Its keys.
    pub keys: Vec<KeyBinding>,
}

/// Something that already answers to a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// Another command, which can lose the key.
    Command {
        /// Its id.
        id: String,
        /// Its title.
        title: String,
    },
    /// A key that cannot be taken.
    Reserved {
        /// What it does.
        title: String,
    },
}

impl Conflict {
    /// The name in the message.
    pub fn title(&self) -> &str {
        match self {
            Conflict::Command { title, .. } | Conflict::Reserved { title } => title,
        }
    }
}

/// Everything that already answers to `candidate`: reserved keys first, then other commands.
pub fn find_conflicts(
    candidate: &KeyBinding,
    owner: &BindingOwner,
    others: &[BindingOwner],
    reserved: &[ReservedKey],
) -> Vec<Conflict> {
    let fixed = reserved
        .iter()
        .filter(|item| item.keys.contains(candidate))
        .map(|item| Conflict::Reserved {
            title: item.title.clone(),
        });
    let commands = others
        .iter()
        .filter(|other| {
            other.id != owner.id
                && other.key_when == owner.key_when
                && other.keys.contains(candidate)
        })
        .map(|other| Conflict::Command {
            id: other.id.clone(),
            title: other.title.clone(),
        });
    fixed.chain(commands).collect()
}

/// "Ctrl+K is already used by X."
pub fn conflict_text(conflicts: &[Conflict], binding: &KeyBinding) -> String {
    let names: Vec<&str> = conflicts.iter().map(Conflict::title).collect();
    format!(
        "{} is already used by {}.",
        shown(&format_shortcut(binding)),
        names.join(" and ")
    )
}

/// The keys the window handles before any command: they cannot be given to a command.
pub fn reserved_keys(palette_shortcut: &str) -> Vec<ReservedKey> {
    let reserved = |title: &str, keys: Vec<KeyBinding>| ReservedKey {
        title: title.to_string(),
        keys,
    };
    let palette = parse_shortcut(palette_shortcut);
    palette
        .map(|binding| reserved("Open the command palette", vec![binding]))
        .into_iter()
        .chain([
            reserved("Open the command palette", vec![bind("Ctrl+Shift+P")]),
            reserved(
                "Copy and paste in the terminal",
                vec![bind("Ctrl+V"), bind("Ctrl+Shift+C")],
            ),
        ])
        .chain(
            MAC_KEYS
                .iter()
                .filter(|_| cfg!(target_os = "macos"))
                .map(|(title, keys)| reserved(title, keys.iter().map(|key| bind(key)).collect())),
        )
        .collect()
}

/// Keys that mean the same in every Mac app, or never reach one.
const MAC_KEYS: [(&str, &[&str]); 7] = [
    ("Copy", &["Ctrl+C"]),
    ("Quit Dawsha", &["Ctrl+Q"]),
    ("Hide Dawsha or the other apps", &["Ctrl+H", "Ctrl+Alt+H"]),
    ("Minimize the window", &["Ctrl+M"]),
    (
        "Take a screenshot",
        &["Ctrl+Shift+3", "Ctrl+Shift+4", "Ctrl+Shift+5"],
    ),
    ("VoiceOver and accessibility", &["Ctrl+F5", "Ctrl+Alt+F5"]),
    ("Show or hide the Dock", &["Ctrl+Alt+D"]),
];
