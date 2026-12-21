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

fn local_remote(name: &str) -> (PathBuf, PathBuf) {
    let root = repo(name);
    let remote = std::env::temp_dir().join(format!(
        "dawsha-desktop-scm-{name}-remote-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&remote);
    fs::create_dir_all(&remote).expect("remote parent should be created");
    git(&remote, &["init", "--bare", "-q"]);
    git(
        &root,
        &[
            "remote",
            "add",
            "origin",
            remote.to_str().expect("remote path is text"),
        ],
    );
    git(&root, &["push", "-q", "-u", "origin", "HEAD"]);
    (root, remote)
}

#[test]
fn stage_all_and_unstage_all_cover_the_matching_file_groups() {
    let folder = repo("all-actions");
    fs::write(folder.join("tracked.txt"), "changed\n").expect("tracked edit should be written");
    fs::write(folder.join("new.txt"), "new\n").expect("new file should be written");
    let folder_text = folder.to_str().expect("temp path is text");
    run_action(folder_text, ScmAction::StageAll, "").expect("stage all should work");
    let status = repo_status(folder_text).expect("staged status should load");
    assert!(status.info.files.iter().all(|file| file.index != '.'));
    run_action(folder_text, ScmAction::UnstageAll, "").expect("unstage all should work");
    let status = repo_status(folder_text).expect("unstaged status should load");
    assert!(status
        .info
        .files
        .iter()
        .all(|file| file.index == '.' || file.untracked));
}

#[test]
fn pushes_and_pulls_using_a_local_bare_remote() {
    let (folder, remote) = local_remote("push-pull");
    let upstream = std::env::temp_dir().join(format!(
        "dawsha-desktop-scm-push-pull-upstream-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&upstream);
    git(
        &std::env::temp_dir(),
        &[
            "clone",
            "-q",
            remote.to_str().expect("remote path is text"),
            upstream.to_str().expect("upstream path is text"),
        ],
    );
    git(&upstream, &["config", "user.name", "Test User"]);
    git(&upstream, &["config", "user.email", "test@example.invalid"]);
    fs::write(upstream.join("remote-change.txt"), "remote\n")
        .expect("remote change should be written");
    git(&upstream, &["add", "--", "remote-change.txt"]);
    git(&upstream, &["commit", "-q", "-m", "remote change"]);
    git(&upstream, &["push", "-q"]);
    let folder_text = folder.to_str().expect("temp path is text");
    run_action(folder_text, ScmAction::Pull, "").expect("pull should work");
    assert_eq!(
        fs::read_to_string(folder.join("remote-change.txt")).expect("pulled file should read"),
        "remote\n"
    );
    fs::write(folder.join("local-change.txt"), "local\n").expect("local change should be written");
    run_action(folder_text, ScmAction::Stage("local-change.txt".into()), "")
        .expect("stage should work");
    run_action(folder_text, ScmAction::Commit, "local change").expect("commit should work");
    run_action(folder_text, ScmAction::Push, "").expect("push should work");
    let branch = git(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let remote_ref = format!("refs/heads/{branch}");
    let remote_head = git(&remote, &["rev-parse", &remote_ref]);
    let local_head = git(&folder, &["rev-parse", "HEAD"]);
    assert_eq!(remote_head, local_head);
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
fn rejects_an_empty_replacement_query_and_non_repository_folder() {
    let folder = repo("empty-query");
    let empty = SearchRequest {
        query: String::new(),
        match_case: false,
        whole_word: false,
        regex: false,
        include: String::new(),
    };
    assert_eq!(
        replace_preview(folder.to_str().expect("temp path is text"), empty, "x")
            .expect_err("empty search should be rejected"),
        "Type something to search for."
    );
    let outside =
        std::env::temp_dir().join(format!("dawsha-desktop-scm-missing-{}", std::process::id()));
    fs::create_dir_all(&outside).expect("non-repository folder should be created");
    assert_eq!(
        run_action(
            outside.to_str().expect("temp path is text"),
            ScmAction::Push,
            ""
        )
        .expect_err("push outside a repository should fail"),
        "This folder is not a git repository."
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
    assert!(conflict.merge.chunks.iter().any(|chunk| matches!(
        chunk,
        dawsha_files::MergeChunk::Conflict { mine, theirs, .. }
            if mine.iter().any(|line| line == "current")
                && theirs.iter().any(|line| line == "incoming")
    )));
    conflict.resolutions[0] = Some(dawsha_files::Resolution::Both);
    save_conflict(folder_text, conflict).expect("resolved conflict should save");
    let saved = fs::read_to_string(folder.join(path)).expect("saved conflict should be readable");
    assert!(saved.contains("current"));
    assert!(saved.contains("incoming"));
}
