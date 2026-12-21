use dawsha_desktop::app::files::scm::{apply_preview, load_conflict, run_action, save_conflict};
use dawsha_desktop::files_ui::ScmAction;
use dawsha_files::{replace_preview, SearchRequest};
use dawsha_git::repo_status;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("dawsha-desktop-scm-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temporary repository should be created");
    git(&path, &["init", "-q"]);
    git(&path, &["config", "core.autocrlf", "false"]);
    git(&path, &["config", "user.name", "Test User"]);
    git(&path, &["config", "user.email", "test@example.invalid"]);
    let arabic_path = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(path.join(arabic_path), "original\n").expect("seed file should be written");
    git(&path, &["add", "."]);
    git(&path, &["commit", "-q", "-m", "initial"]);
    path
}

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("git should run in the temporary repository");
    assert!(
        output.status.success(),
        "git test setup command {args:?} should succeed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn stages_unstages_discards_and_commits_a_path_with_arabic_and_spaces() {
    let folder = repo("operations");
    let path = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(folder.join(path), "changed\n").expect("change should be written");
    run_action(
        folder.to_str().expect("temp path is text"),
        ScmAction::Stage(path.into()),
        "",
    )
    .expect("stage should work");
    assert_eq!(
        repo_status(folder.to_str().expect("temp path is text"))
            .expect("status should load")
            .info
            .files[0]
            .index,
        'M'
    );
    run_action(
        folder.to_str().expect("temp path is text"),
        ScmAction::Unstage(path.into()),
        "",
    )
    .expect("unstage should work");
    assert_eq!(
        repo_status(folder.to_str().expect("temp path is text"))
            .expect("status should load")
            .info
            .files[0]
            .index,
        '.'
    );
    run_action(
        folder.to_str().expect("temp path is text"),
        ScmAction::Discard(path.into()),
        "",
    )
    .expect("discard should work");
    assert_eq!(
        fs::read_to_string(folder.join(path)).expect("restored file should be readable"),
        "original\n"
    );
    fs::write(folder.join(path), "committed\n").expect("new change should be written");
    run_action(
        folder.to_str().expect("temp path is text"),
        ScmAction::Stage(path.into()),
        "",
    )
    .expect("stage should work");
    run_action(
        folder.to_str().expect("temp path is text"),
        ScmAction::Commit,
        "commit text; $(not a command)",
    )
    .expect("commit should work");
    assert!(git(&folder, &["log", "-1", "--format=%s"]).contains("$(not a command)"));
}

#[test]
fn rejects_a_blank_commit_message_and_discards_untracked_files() {
    let folder = repo("untracked");
    let folder_text = folder.to_str().expect("temp path is text");
    assert_eq!(
        run_action(folder_text, ScmAction::Commit, "  ").expect_err("blank commit should fail"),
        "Enter a commit message."
    );
    fs::write(folder.join("new file.txt"), "new\n").expect("untracked file should be written");
    run_action(folder_text, ScmAction::Discard("new file.txt".into()), "")
        .expect("untracked discard should work");
    assert!(!folder.join("new file.txt").exists());
}

#[test]
fn previews_then_applies_replacements_to_arabic_text() {
    let folder = repo("replace");
    let path = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(
        folder.join(path),
        "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} world\n",
    )
    .expect("Arabic text should be written");
    let request = SearchRequest {
        query: "world".into(),
        match_case: true,
        whole_word: false,
        regex: false,
        include: "*.txt".into(),
    };
    let preview = replace_preview(folder.to_str().expect("temp path is text"), request, "team")
        .expect("replacement preview should load");
    assert_eq!(preview.files.len(), 1);
    assert_eq!(
        apply_preview(folder.to_str().expect("temp path is text"), preview)
            .expect("preview should apply"),
        1
    );
    assert_eq!(
        fs::read_to_string(folder.join(path)).expect("replaced file should be readable"),
        "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} team\n"
    );
}

#[test]
fn loads_and_saves_a_three_way_git_conflict() {
    let folder = repo("merge");
    let path = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    git(&folder, &["checkout", "-q", "-b", "incoming"]);
    fs::write(folder.join(path), "incoming\n").expect("incoming edit should be written");
    git(&folder, &["add", "--", path]);
    git(&folder, &["commit", "-q", "-m", "incoming"]);
    git(&folder, &["checkout", "-q", "master"]);
    fs::write(folder.join(path), "current\n").expect("current edit should be written");
    git(&folder, &["add", "--", path]);
    git(&folder, &["commit", "-q", "-m", "current"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&folder)
        .output()
        .expect("merge should run");
    assert!(!merge.status.success(), "edits should conflict");
    let folder_text = folder.to_str().expect("temp path is text");
    let mut conflict = load_conflict(folder_text, path).expect("conflict stages should load");
    assert_eq!(conflict.resolutions.len(), 1);
    conflict.resolutions[0] = Some(dawsha_files::Resolution::Both);
    save_conflict(folder_text, conflict).expect("resolved conflict should save");
    let saved = fs::read_to_string(folder.join(path)).expect("saved conflict should be readable");
    assert!(saved.contains("current"));
    assert!(saved.contains("incoming"));
}
