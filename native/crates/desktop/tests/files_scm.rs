use dawsha_desktop::app::files::git_extras::{add_git_ignore, dirty_report, untracked_folders};
use dawsha_desktop::app::files::history::{file_commit, file_history};
use dawsha_desktop::app::files::scm::{
    apply_hunk, apply_preview, file_diff, list_branches, load_conflict, run_action,
    run_quick_action, save_conflict, session_diff,
};
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, ScmAction, ScmBranch, ScmQuickAction, TabBody};
use dawsha_desktop::settings::Settings;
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
fn source_control_window_accepts_branch_actions_and_renders_the_git_bar() {
    let folder = repo("window-quick-actions");
    let mut window = App::new(None, String::new(), Settings::default());
    window.layout = Layout::Files;
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::SourceControl;
    let _task = app::update(
        &mut window,
        Msg::Files(FilesMsg::ScmBranchName("feature/arabic-branch".into())),
    );
    assert_eq!(window.files.scm.branch_name, "feature/arabic-branch");
    let _task = app::update(
        &mut window,
        Msg::Files(FilesMsg::ScmBranchesDone(Ok(vec![ScmBranch {
            name: "master".into(),
            remote: false,
            current: true,
        }]))),
    );
    assert_eq!(window.files.scm.branches[0].name, "master");
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
    drop(_view);
    let output = Command::new("git")
        .args(["switch", "-c", "feature/arabic-branch"])
        .current_dir(&folder)
        .output()
        .expect("branch creation should run");
    assert!(output.status.success());
    fs::write(folder.join("dirty.txt"), "uncommitted\n").expect("dirty file should be written");
    window.files.scm.status = Some(
        repo_status(folder.to_str().expect("temp path is text")).expect("dirty status should load"),
    );
    window.files.scm.dirty_report = Some(
        dirty_report(folder.to_str().expect("temp path is text"))
            .expect("dirty report should load"),
    );
    let _task = app::update(
        &mut window,
        Msg::Files(FilesMsg::ScmQuick(ScmQuickAction::Switch(ScmBranch {
            name: "master".into(),
            remote: false,
            current: false,
        }))),
    );
    assert_eq!(
        window
            .files
            .scm
            .pending_switch
            .as_ref()
            .map(|branch| branch.name.as_str()),
        Some("master")
    );
    assert_eq!(
        window
            .files
            .scm
            .dirty_report
            .as_ref()
            .map(|report| report.untracked),
        Some(1)
    );
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
    let error = run_quick_action(
        folder.to_str().expect("temp path is text"),
        ScmQuickAction::Switch(ScmBranch {
            name: "master".into(),
            remote: false,
            current: false,
        }),
    )
    .expect_err("dirty switch must be refused");
    assert!(error.contains("uncommitted changes"));
}

#[test]
fn branch_picker_lists_local_and_remote_refs_and_keeps_new_files_out_by_default() {
    let (folder, remote) = local_remote("window-branch-picker");
    git(&folder, &["branch", "local-choice"]);
    git(
        &folder,
        &["push", "origin", "HEAD:refs/heads/remote-choice"],
    );
    git(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(
        &folder,
        &[
            "fetch",
            "origin",
            "+refs/heads/remote-choice:refs/remotes/origin/remote-choice",
        ],
    );
    let branches = list_branches(folder.to_str().expect("temp path is text"))
        .expect("branch picker should load real Git refs");
    assert!(branches
        .iter()
        .any(|branch| branch.name == "local-choice" && !branch.remote));
    assert!(
        branches
            .iter()
            .any(|branch| branch.name == "origin/remote-choice" && branch.remote),
        "remote branches: {branches:?}"
    );
    let path = "new local file.txt";
    fs::write(folder.join(path), "new\n").expect("untracked change should be written");
    run_quick_action(
        folder.to_str().expect("temp path is text"),
        ScmQuickAction::StashAndSwitch(
            ScmBranch {
                name: "local-choice".into(),
                remote: false,
                current: false,
            },
            false,
        ),
    )
    .expect("switch should stash tracked changes only");
    assert!(
        folder.join(path).exists(),
        "untracked files stay unless selected"
    );
}

#[test]
fn files_window_stages_one_hunk_and_confirms_reverting_another() {
    let folder = repo("window-hunks");
    let path = "hunks.txt";
    let baseline = (1..=30)
        .map(|line| format!("line {line}\n"))
        .collect::<String>();
    fs::write(folder.join(path), &baseline).expect("baseline should be written");
    git(&folder, &["add", "--", path]);
    git(&folder, &["commit", "-q", "-m", "hunk baseline"]);
    let changed = baseline
        .replace("line 2\n", "changed 2\n")
        .replace("line 25\n", "changed 25\n");
    fs::write(folder.join(path), &changed).expect("two distant hunks should be written");
    let status =
        repo_status(folder.to_str().expect("temp path is text")).expect("status should load");
    let diff = file_diff(&status, path).expect("hunks should load");
    assert_eq!(diff.hunks.len(), 2);
    let mut window = App::new(None, String::new(), Settings::default());
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::SourceControl;
    let _task = app::update(
        &mut window,
        Msg::Files(FilesMsg::ScmDone(Ok(dawsha_desktop::files_ui::ScmResult {
            status,
            diff: Some(diff.clone()),
            notice: None,
        }))),
    );
    let _task = app::update(
        &mut window,
        Msg::Files(FilesMsg::ScmHunkAction(path.into(), 1, false)),
    );
    assert_eq!(window.files.scm.pending_hunk, Some((path.into(), 1)));
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
    apply_hunk(
        folder.to_str().expect("temp path is text"),
        path,
        &diff.hunks[0].patch,
        true,
    )
    .expect("first hunk should stage independently");
    let indexed = git(&folder, &["show", ":hunks.txt"]);
    assert!(indexed.contains("changed 2"));
    assert!(indexed.contains("line 25"));
    apply_hunk(
        folder.to_str().expect("temp path is text"),
        path,
        &diff.hunks[1].patch,
        false,
    )
    .expect("second hunk should revert independently");
    let working = fs::read_to_string(folder.join(path)).expect("working file should read");
    assert!(working.contains("line 25"));
    assert!(working.contains("changed 2"));
}

#[test]
fn files_window_shows_dirty_and_untracked_reports_and_ignores_a_safe_arabic_folder() {
    let folder = repo("window-git-extras");
    let dir_name = "# ملفات test";
    fs::create_dir(folder.join(dir_name)).expect("untracked folder should be created");
    fs::write(folder.join(dir_name).join("one file.txt"), "new data")
        .expect("untracked file should be written");
    let tracked = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(folder.join(tracked), "tracked edit\n").expect("tracked change should be written");
    let report = dirty_report(folder.to_str().expect("temp path is text"))
        .expect("dirty report should run real Git");
    assert_eq!(report.modified, 1);
    assert_eq!(report.untracked, 1);
    assert_eq!(report.bytes, 8);
    let folders = untracked_folders(folder.to_str().expect("temp path is text"))
        .expect("folder report should run real Git");
    assert_eq!(folders[0].path, format!("{dir_name}/"));
    let (entry, added) = add_git_ignore(folder.to_str().expect("temp path is text"), dir_name)
        .expect("plain untracked folder should be ignored");
    assert!(added);
    assert!(fs::read_to_string(folder.join(".gitignore"))
        .expect("ignore file should read")
        .contains(&entry));
    assert!(
        untracked_folders(folder.to_str().expect("temp path is text"))
            .expect("folder report should refresh")
            .is_empty()
    );
    let mut window = App::new(None, String::new(), Settings::default());
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::SourceControl;
    window.files.scm.dirty_report = Some(report);
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
}

#[test]
fn files_window_loads_commit_details_and_the_file_snapshot_at_that_commit() {
    let folder = repo("window-file-history");
    let path = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(folder.join(path), "version two\n").expect("second version should be written");
    git(&folder, &["add", "--", path]);
    git(&folder, &["commit", "-q", "-m", "second version"]);
    let history = file_history(folder.to_str().expect("temp path is text"), path)
        .expect("file history should load from real Git");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].subject, "second version");
    let detail = file_commit(
        folder.to_str().expect("temp path is text"),
        &history[0].hash,
        path,
    )
    .expect("commit metadata and snapshot should load");
    assert_eq!(detail.text.as_deref(), Some("version two\n"));
    assert_eq!(detail.author, "Test User <test@example.invalid>");
    assert!(detail
        .branches
        .iter()
        .any(|branch| branch == "master" || branch == "main"));
    assert_eq!(detail.files_changed, 1);
    assert_eq!(detail.added, 1);
    assert_eq!(detail.removed, 1);
    assert_eq!(detail.files[0].path, path);
    let mut window = App::new(None, String::new(), Settings::default());
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::SourceControl;
    window.files.scm.selected = Some(path.to_string());
    window.files.scm.history = history;
    window.files.scm.selected_commit = Some(detail.hash.clone());
    window.files.scm.commit_detail = Some(detail);
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
}

#[test]
fn files_window_compares_with_main_merge_base_and_shows_new_files_since_session_baseline() {
    let folder = repo("window-baseline");
    git(&folder, &["switch", "-q", "-c", "main"]);
    git(&folder, &["switch", "-q", "-c", "feature"]);
    git(&folder, &["switch", "-q", "main"]);
    let tracked = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} file.txt";
    fs::write(folder.join(tracked), "main version\n").expect("main should change the file");
    git(&folder, &["add", "--", tracked]);
    git(&folder, &["commit", "-q", "-m", "main update"]);
    git(&folder, &["switch", "-q", "feature"]);
    fs::write(folder.join(tracked), "feature working version\n")
        .expect("feature should edit the file");
    let status =
        repo_status(folder.to_str().expect("temp path is text")).expect("status should load");
    let diff = file_diff(&status, tracked).expect("merge-base diff should load");
    assert_eq!(
        diff.base, "original\n",
        "comparison uses the merge base, not main or HEAD"
    );
    assert!(diff.current.contains("feature working"));

    let baseline = dawsha_git::session_baseline(folder.to_str().expect("temp path is text"))
        .expect("baseline should load");
    let new_path = "new session file.txt";
    fs::write(folder.join(new_path), "new content\n").expect("new file should be written");
    let working_status = repo_status(folder.to_str().expect("temp path is text"))
        .expect("new file status should load");
    let working_diff =
        file_diff(&working_status, new_path).expect("untracked file diff should load");
    assert_eq!(
        working_diff.hunks.len(),
        1,
        "untracked text has an add hunk"
    );
    apply_hunk(
        folder.to_str().expect("temp path is text"),
        new_path,
        &working_diff.hunks[0].patch,
        true,
    )
    .expect("the untracked file hunk should stage");
    assert!(git(&folder, &["show", ":new session file.txt"]).contains("new content"));
    let since = session_diff(
        folder.to_str().expect("temp path is text"),
        new_path,
        &baseline,
    )
    .expect("new file baseline diff should load");
    assert!(since.base.is_empty());
    assert_eq!(since.current, "new content\n");
    assert_eq!(since.hunks.len(), 1);
    let baseline_json = serde_json::json!({ "ref": baseline.reference.clone(), "at": baseline.at, "untracked": baseline.untracked.clone() });
    let since_status =
        dawsha_git::session_status(folder.to_str().expect("temp path is text"), &baseline_json)
            .expect("session status should list new file")
            .status;
    let mut window = App::new(None, String::new(), Settings::default());
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::SourceControl;
    window.files.scm.baseline = Some(baseline);
    window.files.scm.since_status = Some(since_status);
    window.files.scm.since_diff = Some(since);
    window.files.scm.since_selected = Some(new_path.into());
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
}

#[test]
fn selected_image_compares_with_the_main_merge_base_in_the_files_view() {
    let folder = repo("window-image-base");
    let mut image_bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(&mut image_bytes, image::ImageFormat::Png)
        .expect("temporary PNG should encode");
    let baseline = image_bytes.into_inner();
    fs::write(folder.join("picture.png"), &baseline).expect("image should be written");
    git(&folder, &["add", "--", "picture.png"]);
    git(&folder, &["commit", "-q", "-m", "image baseline"]);
    let mut working_bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(2, 2, |_, _| {
        image::Rgb([255, 0, 0])
    }))
    .write_to(&mut working_bytes, image::ImageFormat::Png)
    .expect("working PNG should encode");
    fs::write(folder.join("picture.png"), working_bytes.into_inner())
        .expect("working image should change");
    let main = dawsha_desktop::app::files::scm::image_base(
        folder.to_str().expect("temp path is text"),
        "picture.png",
    )
    .expect("merge-base image should load");
    assert_eq!(main, baseline);
    let mut window = App::new(None, String::new(), Settings::default());
    window
        .files
        .set_folder(Some(folder.to_string_lossy().into_owned()));
    window.files.mode = dawsha_desktop::files_ui::FilesMode::Explorer;
    window.files.select("picture.png");
    window.files.tabs.push(OpenTab {
        path: "picture.png".into(),
        body: TabBody::Loading,
        line: None,
    });
    window.files.active = Some(0);
    window.files.scm.image_base = Some(("picture.png".into(), main));
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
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
