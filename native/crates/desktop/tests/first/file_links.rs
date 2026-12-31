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
fn a_name_with_spaces_is_one_link_without_quotes() {
    let root = temp_root();
    std::fs::write(root.join("src").join("Your notes.png"), "x")
        .expect("temp file should be writable");
    let full = root.join("src").join("Your notes.png");
    let row = format!("  \u{203a} [image] {} (115.8KB)", full.display());

    let segments = existing_file_segments(Path::new(&root), &row);

    let linked: Vec<&str> = segments
        .iter()
        .filter(|segment| segment.link.is_some())
        .map(|segment| segment.text.as_str())
        .collect();
    assert_eq!(linked, [full.to_string_lossy().as_ref()]);
    let shown: String = segments
        .iter()
        .map(|segment| segment.text.as_str())
        .collect();
    assert_eq!(shown, row);
    // Words after a folder that name nothing stay plain text.
    let plain = existing_file_segments(Path::new(&root), "see src/ and other words.png");
    assert!(plain.iter().all(|segment| segment.link.is_none()));
}

#[test]
fn a_file_named_from_home_or_in_full_is_found_outside_the_project() {
    let home = temp_root();
    let file = home.join("src").join("shot.png");
    std::fs::write(&file, "x").expect("temp file should be writable");
    let found = |text: &str| {
        dawsha_desktop::file_links::existing_outside_file(Some(&home), text)
            .map(|path| std::fs::canonicalize(path).expect("the link names a real file"))
    };
    let real = std::fs::canonicalize(&file).ok();
    assert!(real.is_some());
    // Only Windows reads `\` between folders; elsewhere it is a letter of the name.
    let windows_spelling = real.clone().filter(|_| cfg!(windows));
    assert_eq!(found(r"~\src\shot.png"), windows_spelling);
    assert_eq!(found("~/src/shot.png"), real);
    assert_eq!(found(&file.to_string_lossy()), real);
    for none in [
        "src/shot.png",
        "../shot.png",
        "~",
        "~src/shot.png",
        "~/src",
        "~/gone.png",
    ] {
        assert_eq!(found(none), None, "{none}");
    }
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
    assert!(app.files.tabs.is_empty());
    let number = app.file_link_click_number;
    let result = dawsha_files::probe_paths(&root.to_string_lossy(), &["src/main.rs".into()]);
    let _task = app::update(
        &mut app,
        Msg::FileLinkResolved(
            number,
            root.to_string_lossy().into_owned(),
            FileRef {
                path: "src/main.rs".into(),
                line: Some(1),
                column: Some(5),
            },
            result,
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
