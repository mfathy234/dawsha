//! Screens built on the design system may not style iced widgets themselves: no raw buttons,
//! text inputs, styles, colours, fonts, borders or shadows. Older screens are listed in LEGACY
//! until they are rebuilt on `crate::ui`; a rebuilt screen is removed from the list, and the
//! list may only shrink.

use std::path::{Path, PathBuf};

/// Screens not yet rebuilt on the design system.
const LEGACY: &[&str] = &[
    "accounts.rs",
    "branch_picker.rs",
    "chat.rs",
    "companion.rs",
    "delivery.rs",
    "dialogs.rs",
    "files_debug.rs",
    "files_debug_run.rs",
    "files_explorer.rs",
    "files_nav.rs",
    "files_profiler.rs",
    "files_profiler_chart.rs",
    "files_scm.rs",
    "files_testing.rs",
    "files_view.rs",
    "files_viewer.rs",
    "home.rs",
    "home_day.rs",
    "home_limits.rs",
    "home_needs.rs",
    "home_pip.rs",
    "home_ports.rs",
    "home_pr.rs",
    "home_recap.rs",
    "home_sessions.rs",
    "home_upnext.rs",
    "http.rs",
    "menus.rs",
    "mini.rs",
    "missions.rs",
    "missions_details.rs",
    "missions_wizard.rs",
    "panel.rs",
    "pr_watch.rs",
    "recordings.rs",
    "services.rs",
    "services_graph.rs",
    "services_lists.rs",
    "services_local.rs",
    "services_pages.rs",
    "session.rs",
    "settings.rs",
    "sidebar.rs",
    "skills.rs",
    "svg_path.rs",
    "terminal.rs",
    "tools.rs",
    "usage.rs",
    "widgets.rs",
    "worktrees.rs",
];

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
    let in_tools = path.components().any(|c| c.as_os_str() == "tools");
    in_tools || LEGACY.contains(&name)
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
