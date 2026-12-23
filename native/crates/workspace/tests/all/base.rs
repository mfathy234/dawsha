use crate::common::{git, make_repo};
use dawsha_workspace::file_against_base;
use std::fs;

#[test]
fn returns_the_committed_text_next_to_the_working_copy_and_null_for_a_new_file() {
    let repo = make_repo("base-edit");
    let text = repo.to_string_lossy().into_owned();
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    fs::write(repo.join("src").join("a.ts"), "one\ntwo\n").expect("edit");
    git(&repo, &["commit", "-q", "-am", "edit"]);
    fs::write(repo.join("src").join("a.ts"), "one\ntwo\nthree\n").expect("edit again");
    fs::write(repo.join("src").join("new.ts"), "fresh\n").expect("new file");

    let edited = file_against_base(&text, "src/a.ts").expect("base should read");
    assert_eq!(edited.base.as_deref(), Some("one\n"));
    assert_eq!(edited.text, "one\ntwo\nthree\n");
    assert!(!edited.deleted);
    assert_eq!(edited.reason, None);

    let added = file_against_base(&text, "src/new.ts").expect("new file should read");
    assert_eq!(added.base, None);
    assert_eq!(added.text, "fresh\n");
    assert!(file_against_base(&text, "../x").is_err());
}
