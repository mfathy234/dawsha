//! Exercises safe Recycle Bin handoff with temporary folders and a fake bin.

use dawsha_desktop::app::files::trash_project::trash_project_path;
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::{Dialog, FilesMsg};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("dawsha-files-trash-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temporary project should be created");
    path
}

#[test]
fn confirmed_project_path_is_validated_then_sent_to_the_fake_recycle_bin() {
    let root = folder("handoff");
    let target = root.join("nested").join("\u{0645}\u{0644}\u{0641}.txt");
    fs::create_dir_all(target.parent().expect("parent exists"))
        .expect("nested folder should be created");
    fs::write(&target, "content").expect("file should be written");
    let project = root.to_string_lossy().into_owned();
    let settings = Settings {
        recent_folders: vec![project.clone()],
        ..Settings::default()
    };
    let mut window = App::new(None, String::new(), settings);
    window.files.set_folder(Some(project.clone()));
    window.files.dialog = Some(Dialog::Delete {
        path: "nested/\u{0645}\u{0644}\u{0641}.txt".into(),
        kind: dawsha_files::EntryKind::File,
    });
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
    drop(_view);
    let _task = app::update(&mut window, Msg::Files(FilesMsg::DialogConfirm));
    assert!(
        window.files.writing,
        "confirmed window action starts the trash worker"
    );
    let mut moved = Vec::new();
    trash_project_path(
        std::slice::from_ref(&project),
        &project,
        "nested/\u{0645}\u{0644}\u{0641}.txt",
        |path| {
            moved.push(path.to_path_buf());
            Ok(())
        },
    )
    .expect("known project path should be accepted");
    let resolved = dawsha_git::real_path(&target).expect("target resolves");
    assert_eq!(moved, vec![resolved]);
    assert!(
        root.join("nested/\u{0645}\u{0644}\u{0641}.txt").exists(),
        "fake bin leaves the file untouched"
    );
}

#[test]
fn trash_refuses_unknown_roots_traversal_git_metadata_and_nested_git_folders() {
    let root = folder("refusal");
    fs::create_dir(root.join("safe")).expect("target folder should be created");
    fs::create_dir(root.join("nested")).expect("nested folder should be created");
    fs::create_dir(root.join("nested/.git")).expect("nested Git metadata should be created");
    let project = root.to_string_lossy().into_owned();
    let fake =
        |_path: &Path| -> Result<(), String> { panic!("unsafe paths must not reach the fake bin") };
    for path in ["", "../outside", ".git", "nested"] {
        assert!(trash_project_path(std::slice::from_ref(&project), &project, path, fake).is_err());
    }
    assert!(trash_project_path(&[], &project, "safe", fake).is_err());
    #[cfg(windows)]
    assert!(trash_project_path(std::slice::from_ref(&project), &project, "safe.", fake).is_err());
}

#[test]
fn trash_accepts_a_registered_worktree_of_a_recent_project() {
    let root = folder("recent-root");
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.name", "Test User"]);
    git(&root, &["config", "user.email", "test@example.invalid"]);
    fs::write(root.join("tracked.txt"), "tracked\n").expect("tracked file writes");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "seed"]);
    let worktree = root.with_file_name(format!(
        "dawsha-files-trash-worktree-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&worktree);
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "trash-test",
            worktree.to_str().expect("worktree path is text"),
        ],
    );
    let target = worktree.join("delete.txt");
    fs::write(&target, "delete me").expect("worktree target writes");
    let project = root.to_string_lossy().into_owned();
    let folder = worktree.to_string_lossy().into_owned();
    let mut moved = None;
    trash_project_path(
        std::slice::from_ref(&project),
        &folder,
        "delete.txt",
        |path| {
            moved = Some(path.to_path_buf());
            Ok(())
        },
    )
    .expect("registered worktree is an allowed folder");
    let resolved = dawsha_git::real_path(&target).expect("target resolves");
    assert_eq!(moved, Some(resolved));
}

fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("Git test fixture command starts");
    assert!(output.status.success(), "Git fixture command succeeds");
}

#[cfg(unix)]
#[test]
fn trash_refuses_a_symlink_without_following_it() {
    use std::os::unix::fs::symlink;
    let root = folder("symlink");
    let outside =
        std::env::temp_dir().join(format!("dawsha-files-trash-outside-{}", std::process::id()));
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&outside).expect("outside folder should be created");
    fs::write(outside.join("secret.txt"), "outside").expect("outside file should be written");
    symlink(&outside, root.join("link")).expect("link should be created");
    let project = root.to_string_lossy().into_owned();
    assert!(
        trash_project_path(&[project.clone()], &project, "link/secret.txt", |_| Ok(())).is_err()
    );
    assert!(outside.join("secret.txt").exists());
}
