//! Commit and push keeps the commit when the push fails, and a lossy save encoding is refused.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::files::scm_panel::commit_and_push;
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, TabBody};
use dawsha_desktop::settings::Settings;
use std::process::Command;

fn git(folder: &std::path::Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn a_failed_push_leaves_the_commit_in_place() {
    let root = std::env::temp_dir().join(format!("dawsha-scm2-push-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp repository");
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.name", "Test User"]);
    git(&root, &["config", "user.email", "test@example.invalid"]);
    std::fs::write(root.join("note.txt"), "one\n").expect("file writes");
    let folder = root.to_str().expect("path is text");

    let (hash, failure) = commit_and_push(folder, &["note.txt".to_string()], "first")
        .expect("the commit succeeds without a remote");

    assert!(failure.is_some());
    assert_eq!(git(&root, &["rev-parse", "--short", "HEAD"]), hash);
}

#[test]
fn an_encoding_that_would_lose_characters_is_not_chosen() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some("project".to_string());
    app.files.tabs.push(OpenTab {
        path: "note.txt".to_string(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    let document = EditorDocument::from_bytes("ع".as_bytes(), "note.txt").expect("text loads");
    app.files.editors.insert("note.txt".to_string(), document);

    drop(app::update(
        &mut app,
        Msg::Files(FilesMsg::SaveEncoding("windows-1252".to_string())),
    ));

    let document = &app.files.editors["note.txt"];
    assert_eq!(document.encoding, "utf8");
    assert!(!document.is_dirty());
    assert!(app.files.notice.as_deref().is_some_and(|n| n.contains('ع')));
}
