use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::file_links::{existing_file_segments, FileRef};
use dawsha_desktop::settings::Settings;
use std::path::Path;

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-links-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).expect("temp folder should be available");
    root
}

#[test]
fn existing_arabic_windows_project_paths_keep_the_line_and_column() {
    let root = temp_root();
    std::fs::write(root.join("src").join("ملف.ts"), "const value = 1;")
        .expect("temp file should be writable");

    let segments = existing_file_segments(
        Path::new(&root),
        "Error in src\\ملف.ts:12:8. See missing.ts:2",
    );

    let links: Vec<_> = segments
        .iter()
        .filter_map(|segment| segment.link.as_ref())
        .collect();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].path, "src/ملف.ts");
    assert_eq!(links[0].line, Some(12));
    assert_eq!(links[0].column, Some(8));
    assert!(segments
        .iter()
        .any(|segment| segment.text == "missing.ts:2" && segment.link.is_none()));
}

#[test]
fn quoted_paths_with_spaces_are_linked_only_when_they_resolve_inside_the_root() {
    let root = temp_root();
    std::fs::write(root.join("src").join("my file.rs"), "fn main() {}")
        .expect("temp file should be writable");

    let segments = existing_file_segments(Path::new(&root), "opened \"src/my file.rs(4,2)\"");

    let link = segments.iter().find_map(|segment| segment.link.as_ref());
    assert_eq!(link.map(|link| link.path.as_str()), Some("src/my file.rs"));
    assert_eq!(link.and_then(|link| link.line), Some(4));
    assert_eq!(link.and_then(|link| link.column), Some(2));
}

#[test]
fn a_parent_escape_is_never_linked() {
    let root = temp_root();
    let outside = root
        .parent()
        .unwrap_or(&root)
        .join("dawsha-links-outside.txt");
    std::fs::write(&outside, "private").expect("temp file should be writable");

    let segments = existing_file_segments(Path::new(&root), "../dawsha-links-outside.txt:3");

    assert!(segments.iter().all(|segment| segment.link.is_none()));
}

#[test]
fn clicking_a_terminal_or_chat_file_link_opens_the_files_tab_at_its_column() {
    let root = temp_root();
    std::fs::write(root.join("src").join("main.rs"), "fn main() {}\n")
        .expect("temp file should be writable");
    let mut app = App::new(None, String::new(), Settings::default());

    let _task = app::update(
        &mut app,
        Msg::FileLinkClick(
            root.to_string_lossy().into_owned(),
            FileRef {
                path: "src/main.rs".into(),
                line: Some(1),
                column: Some(5),
            },
        ),
    );
    assert!(app.files.tabs.is_empty());
    app.modifiers = iced::keyboard::Modifiers::CTRL;
    let _task = app::update(
        &mut app,
        Msg::FileLinkClick(
            root.to_string_lossy().into_owned(),
            FileRef {
                path: "src/main.rs".into(),
                line: Some(1),
                column: Some(5),
            },
        ),
    );

    assert_eq!(app.layout, Layout::Files);
    assert_eq!(
        app.files.folder.as_deref(),
        Some(root.to_string_lossy().as_ref())
    );
    assert_eq!(app.files.tabs[0].path, "src/main.rs");
    assert_eq!(app.files.tabs[0].line, Some(1));
    assert_eq!(app.files.tabs[0].column, Some(5));
}
