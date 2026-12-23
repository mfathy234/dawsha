//! Plan analysis: documents become tasks, files are matched, and edits show what must be planned again.

use dawsha_missions::planning::{analyze, source_text, Analysis, Inventory};

fn repo() -> Inventory {
    Inventory {
        root: "/work".into(),
        head: "a".repeat(40),
        files: vec![
            "src/upload.ts".into(),
            "tests/upload.test.ts".into(),
            "README.md".into(),
        ],
    }
}

fn analyzed(source: &str, repos: &[Inventory]) -> Analysis {
    analyze(source, repos).expect("analysis should succeed")
}

#[test]
fn matches_repository_files_keeps_milestones_and_surfaces_questions() {
    let draft = analyzed("# Storage\n- [ ] Update src/upload.ts\n- [x] Done\n# Docs\n- Document README.md\nWhich format?", &[repo()]);
    assert!(draft.questions.contains(&"Which format?".to_string()));
    assert_eq!(
        draft
            .tasks
            .iter()
            .map(|t| t.milestone.as_str())
            .collect::<Vec<_>>(),
        ["Storage", "Docs"]
    );
    assert_eq!(draft.tasks[0].paths, ["src/upload.ts"]);
    assert!(draft.tasks[0]
        .tests
        .contains(&"tests/upload.test.ts".to_string()));
    assert_eq!(draft.tasks[1].needs, ["t1"]);
}

#[test]
fn leaves_ambiguous_ownership_open_and_treats_commands_as_text() {
    let goal = "Update README.md && echo hello";
    let mut other = repo();
    other.root = "/other".into();
    let draft = analyzed(goal, &[repo(), other]);
    assert_eq!(draft.tasks[0].title, goal);
    assert!(draft.tasks[0].paths.is_empty());
    assert!(!draft.questions.is_empty());
    assert!(!draft.tasks[0].tests.contains(&goal.to_string()));
}

#[test]
fn rejects_binary_oversized_and_credential_input() {
    let oversized = "x".repeat(64001);
    let euro = "€".repeat(42667);
    for source in [
        "a\0b",
        oversized.as_str(),
        euro.as_str(),
        "API_KEY=example",
        "-----BEGIN PRIVATE KEY-----",
        "Bearer example-token",
    ] {
        assert!(source_text(source).is_err(), "{source:?} should be refused");
    }
}
