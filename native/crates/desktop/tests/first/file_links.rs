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
    // Files may still show another project.
    app.files.set_folder(Some("C:/another/project".into()));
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

#[test]
fn a_hyperlink_to_a_file_works_on_both_rows_it_is_broken_over() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::Message;
    use dawsha_core::snapshot::{Cursor, LinkRun, Snapshot};
    use dawsha_desktop::file_links::{existing_file_segments, hyperlink_row, hyperlinked};
    let root = temp_root();
    let file = root.join("src").join("my page.tsx");
    std::fs::write(&file, "x").expect("temp file should be writable");
    let mut app = App::new(None, String::new(), Settings::default());
    let session = SessionId(1);
    // As Codex prints `the page (src/my page.tsx:12)` in a narrow pane.
    let lines = vec!["  the page (src/".to_string(), "  my page.tsx:12)".into()];
    app::apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 16,
            rows: 2,
            lines,
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    let path = file.to_string_lossy().replace('\\', "/");
    let url = format!("file:///{}", path.trim_start_matches('/')).replace(' ', "%20");
    let run = |row, col, len| LinkRun {
        row,
        col,
        len,
        url: url.clone(),
    };
    let links = vec![run(0, 12, 4), run(1, 2, 14)];
    app::apply(&mut app, Message::Links { session, links });

    let folder = root.to_string_lossy().into_owned();
    let asked = hyperlink_row(&url).expect("a local file");
    let found = existing_file_segments(&root, &asked);
    app.file_link_cache
        .insert(folder.clone(), asked, found, std::time::Instant::now());
    let at = |row| hyperlinked(&app.file_link_cache, &folder, &app.panes[0], row);
    let page = FileRef {
        path: "src/my page.tsx".into(),
        line: Some(12),
        column: None,
    };
    assert_eq!(at(0), [(12, 16, page.clone())]);
    assert_eq!(at(1), [(2, 16, page)]);

    // The same path in plain words, without a hyperlink.
    let links = Vec::new();
    app::apply(&mut app, Message::Links { session, links });
    std::fs::write(root.join("src").join("long_name.tsx"), "x").expect("temp file");
    app.panes[0].snapshot.lines = vec!["  see src/long_".into(), "  name.tsx:7, then".into()];
    let asked = dawsha_desktop::file_links::screen_rows(&app.panes[0]);
    assert_eq!(asked, ["\"src/long_name.tsx:7\""]);
    let found = existing_file_segments(&root, &asked[0]);
    app.file_link_cache.insert(
        folder.clone(),
        asked[0].clone(),
        found,
        std::time::Instant::now(),
    );
    let at = |row| hyperlinked(&app.file_link_cache, &folder, &app.panes[0], row);
    let long = FileRef {
        path: "src/long_name.tsx".into(),
        line: Some(7),
        column: None,
    };
    assert_eq!(at(0), [(6, 15, long.clone())]);
    assert_eq!(at(1), [(2, 12, long)]);

    for refused in [
        "file://server/share/a.rs",
        "file:////server/share/a.rs",
        "file:///%5C%5Cserver/share/a.rs",
        "https://example.com/a.rs",
    ] {
        assert_eq!(hyperlink_row(refused), None, "{refused}");
    }
}
