mod common;

use common::{git, make_repo};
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

#[test]
fn shows_what_changed_since_the_session_started_in_a_file_with_nothing_uncommitted() {
    let repo = make_repo("diff-committed");
    let text = repo.to_string_lossy().into_owned();
    fs::write(repo.join("src").join("gone.ts"), "brief\n").expect("gone file");
    let started = start(&repo);

    fs::write(
        repo.join("src").join("a.ts"),
        "one\ncommitted in the session\n",
    )
    .expect("edit");
    fs::write(repo.join("src").join("made.ts"), "made and committed\n").expect("made");
    fs::remove_file(repo.join("src").join("b.ts")).expect("delete");
    fs::write(repo.join("README.md"), "changed for a moment\n").expect("readme");
    git(&repo, &["add", "-A", "src/a.ts", "src/made.ts", "src/b.ts"]);
    git(&repo, &["commit", "-q", "-m", "session work"]);
    fs::write(repo.join("README.md"), "hello\n").expect("readme back");
    fs::remove_file(repo.join("src").join("gone.ts")).expect("gone");

    let since =
        |path: &str| file_diff_since(&text, path, Some(&started)).expect("diff should read");
    assert!(since("src/a.ts").contains("+committed in the session"));
    let made = since("src/made.ts");
    assert!(made.contains("new file mode") && made.contains("+made and committed"));
    let deleted = since("src/b.ts");
    assert!(deleted.contains("deleted file mode") && deleted.contains("-one"));
    assert_eq!(since("README.md"), "");
    assert_eq!(since("src/gone.ts"), "");
    assert!(file_diff_since(&text, "../outside.ts", Some(&started)).is_err());
}

#[test]
fn gives_an_empty_diff_without_a_starting_commit() {
    let repo = make_repo("diff-no-start");
    let text = repo.to_string_lossy().into_owned();
    let without = dawsha_git::SessionBaseline {
        reference: None,
        at: 0.0,
        untracked: Vec::new(),
    };
    assert_eq!(
        file_diff_since(&text, "src/a.ts", Some(&without)).expect("diff"),
        ""
    );
    assert_eq!(file_diff_since(&text, "src/a.ts", None).expect("diff"), "");
}

#[test]
fn shows_a_new_untracked_file_as_added_lines() {
    let repo = make_repo("diff-untracked");
    let text = repo.to_string_lossy().into_owned();
    let started = start(&repo);
    fs::write(repo.join("fresh.txt"), "alpha\nbeta\n").expect("fresh");
    let diff = file_diff_since(&text, "fresh.txt", Some(&started)).expect("diff");
    assert_eq!(
        diff,
        "--- /dev/null\n+++ b/fresh.txt\n@@ -0,0 +1,2 @@\n+alpha\n+beta"
    );
}
