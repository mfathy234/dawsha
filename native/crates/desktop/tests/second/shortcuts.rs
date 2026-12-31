//! Shortcut parsing, recording, saving, conflicts and the shortcut sheet, as the Dawsha 1 tests have them.
use dawsha_desktop::shortcuts::{
    bind, conflict_text, format_shortcut, mac_words, matches_binding, record_combo,
    sanitize_keybindings, shown, Conflict, KeyBinding, KeyPress, Recorded,
};
use serde_json::json;

fn press(key: &str) -> KeyPress {
    KeyPress {
        key: key.into(),
        ..KeyPress::default()
    }
}
fn ctrl(key: &str) -> KeyPress {
    KeyPress {
        ctrl: true,
        ..press(key)
    }
}
fn ctrl_shift(key: &str) -> KeyPress {
    KeyPress {
        shift: true,
        ..ctrl(key)
    }
}
fn binding(key: &str, ctrl: bool, shift: bool, alt: bool) -> KeyBinding {
    KeyBinding {
        key: key.into(),
        ctrl,
        shift,
        alt,
    }
}

#[test]
fn prints_and_matches_exact_modifiers() {
    assert_eq!(format_shortcut(&bind("shift+ctrl+r")), "Ctrl+Shift+R");
    assert_eq!(format_shortcut(&bind("alt+1")), "Alt+1");
    let k = bind("Ctrl+K");
    assert!(matches_binding(&ctrl("k"), &k));
    assert!(matches_binding(&ctrl("K"), &k));
    assert!(!matches_binding(&ctrl_shift("k"), &k));
    assert!(!matches_binding(&press("k"), &k));
    assert!(!matches_binding(
        &KeyPress {
            meta: true,
            ..ctrl("k")
        },
        &k
    ));
    assert!(matches_binding(&ctrl("Enter"), &bind("Ctrl+Enter")));
    let period = bind("Ctrl+Shift+.");
    assert!(matches_binding(&ctrl_shift(">"), &period));
    assert!(matches_binding(&ctrl_shift("."), &period));
    assert!(!matches_binding(&ctrl("."), &period));
    assert_eq!(format_shortcut(&period), "Ctrl+Shift+.");
}

#[test]
fn recording_waits_for_a_real_key_and_needs_ctrl_or_alt() {
    let modifier = KeyPress {
        ctrl: true,
        ..press("Control")
    };
    assert_eq!(record_combo(&modifier), Recorded::Waiting);
    assert_eq!(record_combo(&press("Escape")), Recorded::Cancel);
    for bad in [
        press("k"),
        KeyPress {
            shift: true,
            ..press("k")
        },
        KeyPress {
            meta: true,
            ..press("k")
        },
        ctrl("é"),
    ] {
        assert!(
            matches!(record_combo(&bad), Recorded::Invalid(_)),
            "{bad:?}"
        );
    }
    assert_eq!(
        record_combo(&ctrl_shift("k")),
        Recorded::Binding(binding("k", true, true, false))
    );
    for (key, name) in [
        ("ArrowLeft", "ArrowLeft"),
        ("F5", "F5"),
        (",", ","),
        (" ", "Space"),
    ] {
        assert_eq!(
            record_combo(&ctrl(key)),
            Recorded::Binding(binding(name, true, false, false))
        );
    }
}

#[test]
fn keeps_good_saved_entries_and_drops_the_rest() {
    let raw = json!({ "a.b": "cmd+shift+k", "c.d": "", "e.f": "banana", "g.h": 5, "": "Ctrl+K" });
    let clean = sanitize_keybindings(&raw);
    assert_eq!(clean.len(), 2);
    assert_eq!(clean["a.b"], "Ctrl+Shift+K");
    assert_eq!(clean["c.d"], "");
    assert!(sanitize_keybindings(&json!(null)).is_empty());
    assert!(sanitize_keybindings(&json!([])).is_empty());
    let long = "x".repeat(121);
    assert!(sanitize_keybindings(&json!({ long: "Ctrl+K" })).is_empty());
    let many: serde_json::Map<_, _> = (0..500)
        .map(|i| (format!("id{i}"), json!("Ctrl+K")))
        .collect();
    assert_eq!(
        sanitize_keybindings(&serde_json::Value::Object(many)).len(),
        400
    );
}

#[test]
fn a_mac_reads_command_and_option_where_windows_reads_ctrl_and_alt() {
    for (saved, mac) in [
        ("Ctrl+K", "Cmd+K"),
        ("Ctrl K", "Cmd K"),
        ("Ctrl+Shift+Alt+ArrowLeft", "Cmd+Shift+Option+ArrowLeft"),
        ("Shift+Alt+R", "Shift+Option+R"),
        ("Close tab (Ctrl+W)", "Close tab (Cmd+W)"),
        (
            "Use Ctrl or Alt with a key.",
            "Use Cmd or Option with a key.",
        ),
        ("Ctrl+Tab", "Ctrl+Tab"),
        ("Ctrl+Shift+Tab", "Ctrl+Shift+Tab"),
        ("Ctrl+` opens the shell", "Ctrl+` opens the shell"),
        ("F12", "F12"),
    ] {
        assert_eq!(mac_words(saved), mac);
        assert_eq!(mac_words(mac), mac, "said twice");
        let here = if cfg!(target_os = "macos") {
            mac
        } else {
            saved
        };
        assert_eq!(shown(saved), here);
    }
    let taken = [Conflict::Reserved {
        title: "Search".into(),
    }];
    let said = conflict_text(&taken, &bind("Ctrl+K"));
    assert_eq!(said, shown("Ctrl+K is already used by Search."));
    assert_eq!(format_shortcut(&bind("Ctrl+K")), "Ctrl+K", "what is saved");
}
