//! Replace in files and moving several tree entries never lose a file's text.

use dawsha_desktop::app::files::replace::apply_checked;
use dawsha_desktop::app::files::shell::run;
use dawsha_desktop::files_shell::TreeQuestion;
use dawsha_files::{replace_preview, SearchRequest};
use std::fs;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-nav-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("into")).expect("temp folder");
    fs::write(root.join("a.txt"), "old\r\nold\r\n").expect("a");
    fs::write(root.join("b.txt"), "old\n").expect("b");
    root
}

fn request() -> SearchRequest {
    SearchRequest {
        query: "old".into(),
        match_case: true,
        whole_word: false,
        regex: false,
        include: String::new(),
    }
}

#[test]
fn nothing_is_written_when_one_target_is_unsaved_or_changed() {
    let root = folder("replace");
    let text = root.to_str().expect("path");
    let preview = replace_preview(text, request(), "new").expect("preview");

    let error = apply_checked(text, preview.clone(), &["b.txt".into()], None).expect_err("unsaved");
    assert!(error.contains("b.txt"));

    fs::write(root.join("b.txt"), "someone else\n").expect("b");
    let error = apply_checked(text, preview, &[], None).expect_err("changed");
    assert!(error.contains("b.txt"));
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).expect("a"),
        "old\r\nold\r\n"
    );

    let preview = replace_preview(text, request(), "new").expect("preview");
    assert_eq!(apply_checked(text, preview, &[], None), Ok(1));
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).expect("a"),
        "new\r\nnew\r\n"
    );
    assert_eq!(
        fs::read_dir(&root).expect("folder").count(),
        3,
        "no temporary file stays"
    );
}

#[test]
fn a_move_never_overwrites() {
    let root = folder("move");
    fs::write(root.join("into/a.txt"), "kept").expect("kept");
    let question = TreeQuestion::Move {
        from: vec!["b.txt".into(), "a.txt".into()],
        into: "into".into(),
    };
    let (done, error) = run(root.to_str().expect("path"), &[], question).expect_err("taken");
    assert_eq!(
        done,
        [("b.txt".to_string(), Some("into/b.txt".to_string()))]
    );
    assert!(error.starts_with("a.txt"));
    assert_eq!(
        fs::read_to_string(root.join("into/a.txt")).expect("kept"),
        "kept"
    );
    assert!(root.join("a.txt").exists());
}
