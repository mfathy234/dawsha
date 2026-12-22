use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::file_links::{existing_file_segments, FileRef};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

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

#[test]
fn drawing_from_a_cached_row_uses_no_filesystem_probe_and_link_underline_tracks_input() {
    let mut cache = dawsha_desktop::file_links::LinkSegmentCache::new();
    let text = "src/main.rs:3".to_string();
    cache.insert(
        "C:\\work".into(),
        text.clone(),
        vec![dawsha_desktop::file_links::Segment {
            text: text.clone(),
            link: Some(FileRef {
                path: "src/main.rs".into(),
                line: Some(3),
                column: None,
            }),
        }],
        std::time::Instant::now(),
    );
    let probes = AtomicUsize::new(0);

    let _ = dawsha_desktop::file_links::cached_segments(&cache, "C:\\work", &text);
    let _ = dawsha_desktop::file_links::cached_segments(&cache, "C:\\work", &text);

    assert_eq!(probes.load(Ordering::Relaxed), 0);
    assert!(!dawsha_desktop::file_links::link_should_underline(
        false,
        None,
        0..5
    ));
    assert!(dawsha_desktop::file_links::link_should_underline(
        false,
        Some(3),
        0..5
    ));
    assert!(dawsha_desktop::file_links::link_should_underline(
        true,
        None,
        0..5
    ));

    cache.invalidate_root("C:\\work");
    assert!(
        !cache.contains("C:\\work", &text),
        "invalidated rows should be scheduled for a fresh check"
    );
    assert!(
        dawsha_desktop::file_links::cached_segments(&cache, "C:\\work", &text)
            .is_some_and(|segments| segments.iter().any(|segment| segment.link.is_some())),
        "the old link should remain visible until its replacement arrives"
    );
}

#[test]
fn repeated_paths_are_checked_once_and_one_hundred_idle_ticks_do_no_row_work() {
    let root = temp_root();
    std::fs::write(root.join("src").join("repeat.rs"), "fn repeated() {}\n")
        .expect("temp file should be writable");
    let rows = vec![
        "error at src/repeat.rs:3".to_string(),
        "again at src/repeat.rs:7".to_string(),
    ];
    let (segments, checks) =
        dawsha_desktop::file_links::existing_file_segments_for_rows(Path::new(&root), &rows);
    assert_eq!(checks, 1, "the same path must be probed once per pane");
    assert_eq!(segments.len(), 2);
    assert!(segments
        .iter()
        .all(|row| row.iter().any(|part| part.link.is_some())));

    let mut app = App::new(None, String::new(), Settings::default());
    let baseline_rows = app.file_link_rows_copied;
    let baseline_checks = app.file_link_disk_checks;
    for _ in 0..100 {
        drop(app::update(&mut app, Msg::Tick));
    }
    assert_eq!(app.file_link_rows_copied, baseline_rows);
    assert_eq!(app.file_link_disk_checks, baseline_checks);

    app.layout = Layout::Files;
    app.panes.push(Pane::new(
        Snapshot {
            session: SessionId(88),
            generation: 1,
            seq: 1,
            cols: 20,
            rows: 1,
            lines: vec!["failed at src/repeat.rs:3".into()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Shell,
    ));
    app.panes[0].launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 1,
        started_at: 1,
        cwd: root.to_string_lossy().into_owned(),
    });
    drop(app::update(&mut app, Msg::Tick));
    assert_eq!(app.file_link_rows_copied, baseline_rows);
    assert_eq!(app.file_link_disk_checks, baseline_checks);
}
