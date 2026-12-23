//! Saved review comments: none is lost on a save, and a path that leaves the project is refused.

use dawsha_desktop::app::files::review::settle;
use dawsha_desktop::app::App;
use dawsha_desktop::review_drafts::{parse, sendable, to_json};
use dawsha_desktop::settings::Settings;
use serde_json::json;

fn draft(id: &str, path: &str) -> serde_json::Value {
    json!({
        "id": id, "folder": r"C:\work\acme", "path": path, "line": 3, "hash": "abc",
        "snippet": [], "text": "check this", "status": "open", "createdAt": 1
    })
}

#[test]
fn only_paths_inside_the_project_are_read() {
    let saved = json!([
        draft("ok", "src/a.ts"),
        draft("up", "../secret.txt"),
        draft("root", r"C:\Windows\win.ini"),
        draft("share", r"\\server\share\a.ts"),
    ]);
    let drafts = parse(Some(&saved));
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].id, "ok");
}

#[test]
fn a_typed_comment_is_saved_when_another_file_is_shown() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.set_folder(Some(r"C:\work\acme".into()));
    app.files.scm.selected = Some("src/b.ts".into());
    app.files.scm.panel.editing = parse(Some(&json!([draft("typed", "src/a.ts")]))).pop();

    settle(&mut app);

    assert!(app.files.scm.panel.editing.is_none());
    assert_eq!(app.settings.review_drafts.len(), 1);
    assert_eq!(app.settings.review_drafts[0].id, "typed");
}

#[test]
fn words_still_in_the_box_at_close_are_saved_and_never_sent() {
    let mut row = draft("typed", "src/a.ts");
    row["text"] = json!("");
    row["typed"] = json!("half a thought");

    let drafts = parse(Some(&json!([row])));

    assert!(sendable(&drafts, r"C:\work\acme").is_empty());
    assert_eq!(to_json(&drafts)[0]["typed"], "half a thought");
}
