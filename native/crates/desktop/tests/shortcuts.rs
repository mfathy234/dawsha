//! Shortcut parsing, recording, saving, conflicts and the shortcut sheet, as the Electron tests have them.
use dawsha_desktop::shortcut_sheet::{
    build_sheet, filter_sheet, fixed_entries, sheet_group_for, SheetCommand,
};
use dawsha_desktop::shortcuts::{
    bind, conflict_text, effective_keys, find_conflicts, format_shortcut, matches_binding,
    override_for, parse_shortcut, record_combo, reserved_keys, sanitize_keybindings, BindingOwner,
    Conflict, KeyBinding, KeyPress, Recorded,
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
fn reads_modifiers_and_keys_without_case() {
    assert_eq!(
        parse_shortcut("Ctrl+K"),
        Some(binding("k", true, false, false))
    );
    assert_eq!(
        parse_shortcut("control+shift+p"),
        Some(binding("p", true, true, false))
    );
    assert_eq!(
        parse_shortcut("Alt+3"),
        Some(binding("3", false, false, true))
    );
    assert_eq!(
        parse_shortcut("Ctrl+Alt+ArrowLeft").map(|b| b.key),
        Some("ArrowLeft".into())
    );
    assert_eq!(parse_shortcut("ctrl+f5").map(|b| b.key), Some("F5".into()));
    assert_eq!(
        parse_shortcut("ctrl+shift+alt+end").map(|b| b.key),
        Some("End".into())
    );
    assert_eq!(
        parse_shortcut("Cmd+K"),
        Some(binding("k", true, false, false))
    );
    assert_eq!(
        parse_shortcut("Meta+K"),
        Some(binding("k", true, false, false))
    );
    for bad in ["K", "Shift+K", "Ctrl+Banana", "Ctrl+", ""] {
        assert_eq!(parse_shortcut(bad), None, "{bad}");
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
fn resolves_effective_keys_and_overrides() {
    let defaults = vec![bind("Ctrl+K"), bind("Ctrl+P")];
    assert_eq!(effective_keys(&defaults, None), defaults);
    assert!(effective_keys(&defaults, Some("")).is_empty());
    assert_eq!(
        effective_keys(&defaults, Some("Ctrl+Shift+J")),
        vec![bind("Ctrl+Shift+J")]
    );
    assert_eq!(override_for(&[bind("Ctrl+K")], &bind("Ctrl+K")), None);
    assert_eq!(
        override_for(&[bind("Ctrl+K")], &bind("Ctrl+J")),
        Some("Ctrl+J".into())
    );
    assert_eq!(override_for(&[], &bind("Ctrl+J")), Some("Ctrl+J".into()));
}

fn owner(id: &str, title: &str, keys: &[&str], scope: bool, when: bool) -> BindingOwner {
    BindingOwner {
        id: id.into(),
        title: title.into(),
        keys: keys.iter().map(|k| bind(k)).collect(),
        scope_grid: scope,
        key_when: when,
    }
}

fn conflict_ids(found: &[Conflict]) -> Vec<String> {
    found
        .iter()
        .filter_map(|c| match c {
            Conflict::Command { id, .. } => Some(id.clone()),
            Conflict::Reserved { .. } => None,
        })
        .collect()
}

#[test]
fn finds_conflicts_as_electron_does() {
    let owners = [
        owner("a", "Open Files", &["Ctrl+Shift+E"], false, false),
        owner("b", "Open Work", &["Ctrl+Shift+W"], true, false),
        owner(
            "c",
            "Next tab",
            &["Ctrl+Tab", "Ctrl+Alt+ArrowRight"],
            false,
            false,
        ),
        owner("d", "Terminal only", &["Ctrl+Shift+E"], false, true),
    ];
    let me = owner("me", "My command", &[], false, false);
    let reserved = reserved_keys("Ctrl+K");
    let found = find_conflicts(&bind("Shift+Ctrl+E"), &me, &owners, &reserved);
    assert_eq!(conflict_ids(&found), ["a"]);
    assert_eq!(
        conflict_text(&found, &bind("Ctrl+Shift+E")),
        "Ctrl+Shift+E is already used by Open Files."
    );
    let found = find_conflicts(&bind("Ctrl+Alt+ArrowRight"), &me, &owners, &reserved);
    assert_eq!(conflict_ids(&found), ["c"]);
    assert!(find_conflicts(&bind("Ctrl+Shift+E"), &owners[0], &owners[..1], &reserved).is_empty());
    assert!(find_conflicts(&bind("Ctrl+Shift+Y"), &me, &owners, &reserved).is_empty());
    let keyed = BindingOwner {
        key_when: true,
        ..me.clone()
    };
    assert_eq!(
        conflict_ids(&find_conflicts(
            &bind("Ctrl+Shift+E"),
            &keyed,
            &owners,
            &reserved
        )),
        ["d"]
    );
    assert_eq!(
        find_conflicts(&bind("Ctrl+K"), &me, &owners, &reserved),
        [Conflict::Reserved {
            title: "Open the command palette".into()
        }]
    );
    assert_eq!(
        find_conflicts(
            &bind("Alt+Space"),
            &me,
            &owners,
            &reserved_keys("Alt+Space")
        ),
        [Conflict::Reserved {
            title: "Open the command palette".into()
        }]
    );
    assert!(matches!(
        find_conflicts(&bind("Ctrl+V"), &me, &owners, &reserved)[0],
        Conflict::Reserved { .. }
    ));
}

fn command(id: &str, title: &str, shortcut: Option<&str>) -> SheetCommand {
    SheetCommand {
        id: id.into(),
        title: title.into(),
        shortcut: shortcut.map(String::from),
    }
}

#[test]
fn builds_and_filters_the_shortcut_sheet() {
    for (id, group) in [
        ("session.new", "Sessions"),
        ("pane.maximize", "Panes"),
        ("terminal.copy-reply", "Terminal"),
        ("pane.find", "Terminal"),
        ("view.settings", "Views"),
        ("something.else", "General"),
    ] {
        assert_eq!(sheet_group_for(id), group);
    }
    let groups = build_sheet(
        &[
            command("session.new", "New session", Some("Ctrl+N")),
            command("session.new", "New session", Some("Ctrl+N")),
            command("pane.diff", "Show git diff", None),
            command("pane.maximize", "Maximize the pane", Some("Ctrl+Enter")),
        ],
        &fixed_entries("Ctrl+K"),
    );
    let names: Vec<_> = groups.iter().map(|g| g.label).collect();
    assert_eq!(names, ["Sessions", "Panes", "Terminal", "Views", "General"]);
    assert_eq!(groups[0].entries.len(), 1);
    assert!(!groups
        .iter()
        .flat_map(|g| &g.entries)
        .any(|e| e.title == "Show git diff"));

    let mut commands = vec![command(
        "pane.maximize",
        "Expand the pane",
        Some("Ctrl+Enter"),
    )];
    for i in 1..=9 {
        let title = format!("Focus pane {i}");
        let keys = format!("Ctrl+{i}");
        commands.push(command(&format!("pane.focus-{i}"), &title, Some(&keys)));
    }
    let groups = build_sheet(&commands, &[]);
    let rows: Vec<_> = groups[0]
        .entries
        .iter()
        .map(|e| (e.title.as_str(), e.keys.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Expand the pane", "Ctrl+Enter"),
            ("Focus pane 1–9", "Ctrl+1…9")
        ]
    );
    for query in ["focus pane 3", "ctrl+3"] {
        let found = filter_sheet(&groups, query);
        assert_eq!(found[0].entries.len(), 1);
        assert_eq!(found[0].entries[0].title, "Focus pane 1–9");
    }
    assert!(filter_sheet(&groups, "nothing here").is_empty());
    assert_eq!(filter_sheet(&groups, "  "), groups);
}
