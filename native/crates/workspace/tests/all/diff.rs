use crate::common::make_repo;
use dawsha_git::session_baseline;
use dawsha_workspace::file_diff_since;
use std::fs;

fn start(repo: &std::path::Path) -> dawsha_git::SessionBaseline {
    session_baseline(&repo.to_string_lossy()).expect("baseline should be recorded")
}

#[test]
fn shows_only_what_changed_after_the_session_started() {
    let repo = make_repo("diff-during");
    let text = repo.to_string_lossy().into_owned();
    fs::write(repo.join("src").join("a.ts"), "one\nbefore the session\n").expect("edit before");
    let started = start(&repo);
    fs::write(
        repo.join("src").join("a.ts"),
        "one\nbefore the session\nand during it\n",
    )
    .expect("edit during");

    let diff = file_diff_since(&text, "src/a.ts", Some(&started)).expect("diff should read");
    assert!(diff.contains("+and during it"));
    assert!(!diff.contains("+before the session"));
}
