//! Screens built on the design system may not style iced widgets themselves: no raw buttons,
//! text inputs, styles, colours, fonts, borders or shadows. Older screens are listed in LEGACY
//! until they are rebuilt on `crate::ui`; a rebuilt screen is removed from the list, and the
//! list may only shrink.

use std::path::{Path, PathBuf};

/// Screens not yet rebuilt on the design system.
const LEGACY: &[&str] = &[];

/// Things only the design system may do.
const BANNED: &[&str] = &[
    "button(",
    "button::",
    "text_input(",
    "text_input::",
    ".style(",
    "Color::",
    "Color {",
    "Border {",
    "Shadow {",
    "Background::",
    "Font::",
    "Font {",
    "container::Style",
    "toggler(",
    "checkbox(",
    "from_rgb",
    "widgets::",
    "text_editor(",
];

/// Whether `code` uses `banned` as its own word, or `.size(` with a raw number.
fn uses(code: &str, banned: &str) -> bool {
    code.match_indices(banned).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let joined = before.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !(banned.ends_with('(') && !banned.starts_with('.') && joined)
    })
}

fn raw_size(code: &str) -> bool {
    code.match_indices(".size(")
        .any(|(at, _)| code[at + 6..].starts_with(|c: char| c.is_ascii_digit()))
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("view folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn legacy(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    LEGACY.contains(&name)
}

#[test]
fn rebuilt_screens_use_only_the_design_system() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view");
    let mut all = Vec::new();
    files(&root, &mut all);
    let mut problems = Vec::new();
    for path in all.iter().filter(|p| !legacy(p)) {
        let source = std::fs::read_to_string(path).expect("source");
        for (number, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for banned in BANNED {
                if uses(code, banned) {
                    problems.push(format!("{}:{}: `{banned}`", path.display(), number + 1));
                }
            }
            if raw_size(code) {
                problems.push(format!(
                    "{}:{}: a raw `.size(` number",
                    path.display(),
                    number + 1
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "Use crate::ui components instead:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_legacy_list_only_names_screens_that_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view");
    for name in LEGACY {
        assert!(
            root.join(name).exists(),
            "{name} is listed as legacy but no longer exists; remove it from LEGACY"
        );
    }
}

#[test]
fn a_confirmation_names_the_item_on_its_button() {
    use dawsha_desktop::ui::dialog::{confirm_label, confirm_title, shorten, Verb};
    assert_eq!(confirm_title(Verb::Close, "session"), "Close this session?");
    assert_eq!(
        confirm_label(Verb::Delete, "orders.ts"),
        "Delete “orders.ts”"
    );
    let long = confirm_label(Verb::Remove, "a very long connection name that runs on");
    assert!(
        long.starts_with("Remove “") && long.contains('…') && long.chars().count() <= 8 + 28 + 1
    );
    assert_eq!(shorten("abc", 28), "abc");
    assert_eq!(
        shorten("ملف الطلبات الشهرية للعملاء في الرياض", 10)
            .chars()
            .count(),
        10
    );
}

/// Whether `text` holds UTF-8 that was once read as Windows-1252, such as two characters where a
/// middle dot, an ellipsis or an Arabic letter was meant.
fn garbled(text: &str) -> bool {
    let second = |c: char| {
        ('\u{80}'..='\u{BF}').contains(&c)
            || "\u{20AC}\u{201A}\u{192}\u{201E}\u{2026}\u{2020}\u{2021}\u{2C6}\u{2030}\u{160}\u{2039}\u{152}\u{17D}\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{2DC}\u{2122}\u{161}\u{203A}\u{153}\u{17E}\u{178}"
                .contains(c)
    };
    let mut before = ' ';
    text.chars().any(|c| {
        let found = match before {
            '\u{C2}' | '\u{C3}' | '\u{D8}' | '\u{D9}' => second(c),
            '\u{E2}' => c == '\u{20AC}' || c == '\u{2020}' || c == '\u{2C6}',
            _ => false,
        };
        before = c;
        found
    })
}

#[test]
fn no_source_file_has_a_byte_order_mark_or_garbled_text() {
    assert!(garbled("a \u{C2}\u{B7} b") && garbled("Checking\u{E2}\u{20AC}\u{A6}"));
    assert!(!garbled("مرحبا · … − é"));
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(crates).expect("crates folder") {
        let source = entry.expect("entry").path().join("src");
        if source.is_dir() {
            files(&source, &mut all);
        }
    }
    let problems: Vec<String> = all
        .iter()
        .filter(|path| {
            let text = std::fs::read_to_string(path).expect("source");
            text.starts_with('\u{FEFF}') || garbled(&text)
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        problems.is_empty(),
        "Re-save as UTF-8:\n{}",
        problems.join("\n")
    );
}
