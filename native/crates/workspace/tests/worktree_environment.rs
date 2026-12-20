//! Local files for a new worktree: the main checkout as the source, `.worktreeinclude` rules, link refusals and rollback.

mod common;

use common::{git, link_dir, temp_folder};
use dawsha_workspace::{
    copy_worktree_environment, create_session_worktree, inspect_worktree_setup, is_path_inside,
    save_worktree_setup, MainCheckouts, PendingWorktrees, WorktreeStore,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn repo(name: &str) -> PathBuf {
    let root = temp_folder(name);
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "Test"]);
    git(&root, &["config", "user.email", "test@example.com"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    fs::write(
        root.join(".gitignore"),
        ".env*\nconfig/\n*.pem\nnode_modules/\n",
    )
    .expect("gitignore");
    fs::write(root.join("package-lock.json"), "{}").expect("lock");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "initial"]);
    dawsha_git::real_path(&root).expect("real root")
}

fn store() -> WorktreeStore {
    WorktreeStore::new(PendingWorktrees::new(Vec::new(), Box::new(|_| {})))
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("read file")
}

#[cfg(windows)]
#[test]
fn checks_canonical_path_boundaries_without_accepting_sibling_prefixes() {
    assert!(is_path_inside(
        Path::new("C:\\repo"),
        Path::new("C:\\repo\\config\\dev.json")
    ));
    assert!(is_path_inside(
        Path::new("C:\\repo"),
        Path::new("c:\\REPO\\file")
    ));
    assert!(!is_path_inside(
        Path::new("C:\\repo"),
        Path::new("C:\\repo-other\\file")
    ));
    assert!(!is_path_inside(
        Path::new("/repo"),
        Path::new("/repo/../outside")
    ));
    assert!(!is_path_inside(Path::new("/repo"), Path::new("/repo")));
}

#[test]
fn inspects_the_main_checkout_even_when_opened_from_a_linked_worktree() {
    let root = repo("env-inspect");
    let linked = root.join("linked");
    git(
        &root,
        &["worktree", "add", "-qb", "other", &linked.to_string_lossy()],
    );
    fs::write(root.join(".env"), "PRIVATE=local").expect("env");
    fs::write(root.join(".env.example"), "PRIVATE=example").expect("example");
    fs::create_dir_all(root.join("node_modules")).expect("node_modules");
    fs::write(root.join("node_modules").join(".env"), "skip").expect("skip");
    let mut checkouts = MainCheckouts::new();
    let result = inspect_worktree_setup(&mut checkouts, &linked.to_string_lossy(), Instant::now())
        .expect("inspect");
    assert_eq!(result.suggestions, vec![".env".to_string()]);
    assert!(result.commands.iter().any(|item| item.command == "npm ci"));
    save_worktree_setup(
        &mut checkouts,
        &linked.to_string_lossy(),
        ".env\n",
        Instant::now(),
    )
    .expect("save");
    assert_eq!(text(&root.join(".worktreeinclude")), ".env\n");
    assert!(!linked.join(".worktreeinclude").exists());
}

#[test]
fn copies_ignored_selections_only_with_negation_and_explicit_private_key_opt_in() {
    let root = repo("env-copy");
    let destination = root.join("destination");
    fs::create_dir_all(&destination).expect("destination");
    fs::write(
        root.join(".worktreeinclude"),
        ".env*\n!.env.example\n*.pem\npackage-lock.json\n",
    )
    .expect("include");
    fs::write(root.join(".env"), "PRIVATE=local").expect("env");
    fs::write(root.join(".env.example"), "example").expect("example");
    fs::write(root.join("cert.pem"), "chosen").expect("pem");
    let mut checkouts = MainCheckouts::new();
    let copied = copy_worktree_environment(
        &mut checkouts,
        &root.to_string_lossy(),
        &destination.to_string_lossy(),
        50 * 1024 * 1024,
        Instant::now(),
    )
    .expect("copy");
    assert_eq!((copied.files, copied.bytes), (2, 19));
    assert_eq!(text(&destination.join(".env")), "PRIVATE=local");
    assert!(!destination.join("package-lock.json").exists());
    assert!(!destination.join(".env.example").exists());
    fs::write(destination.join(".env"), "changed").expect("change copy");
    assert_eq!(text(&root.join(".env")), "PRIVATE=local");
}

#[test]
fn fails_before_copying_when_selections_exceed_the_size_limit() {
    let root = repo("env-limit");
    let destination = root.join("destination");
    fs::create_dir_all(&destination).expect("destination");
    fs::write(root.join(".worktreeinclude"), ".env*\n").expect("include");
    fs::write(root.join(".env"), "12345").expect("env");
    fs::write(root.join(".env.local"), "67890").expect("local");
    let mut checkouts = MainCheckouts::new();
    let error = copy_worktree_environment(
        &mut checkouts,
        &root.to_string_lossy(),
        &destination.to_string_lossy(),
        8,
        Instant::now(),
    )
    .expect_err("over the limit");
    assert!(error.to_lowercase().contains("limit"));
    assert!(!destination.join(".env").exists());
}

#[test]
fn refuses_outside_source_and_destination_junctions() {
    let root = repo("env-junction");
    let outside = temp_folder("env-junction-outside");
    let destination = root.join("destination");
    fs::create_dir_all(&destination).expect("destination");
    fs::write(root.join(".worktreeinclude"), "config/\n").expect("include");
    fs::write(outside.join(".env"), "private").expect("outside env");
    link_dir(&outside, &root.join("config"));
    let mut checkouts = MainCheckouts::new();
    let now = Instant::now();
    assert!(copy_worktree_environment(
        &mut checkouts,
        &root.to_string_lossy(),
        &destination.to_string_lossy(),
        1 << 20,
        now
    )
    .is_err());
    fs::remove_dir(root.join("config")).expect("remove junction");
    fs::create_dir_all(root.join("config")).expect("config");
    fs::write(root.join("config").join(".env"), "local").expect("local");
    link_dir(&outside, &destination.join("config"));
    assert!(copy_worktree_environment(
        &mut checkouts,
        &root.to_string_lossy(),
        &destination.to_string_lossy(),
        1 << 20,
        now
    )
    .is_err());
    assert_eq!(text(&outside.join(".env")), "private");
}

#[test]
fn refuses_an_external_include_file_for_both_reads_and_writes() {
    let root = repo("env-include-link");
    let outside = temp_folder("env-include-outside");
    fs::write(outside.join("include"), ".env\n").expect("include");
    link_dir(&outside, &root.join(".worktreeinclude"));
    let mut checkouts = MainCheckouts::new();
    let now = Instant::now();
    assert!(inspect_worktree_setup(&mut checkouts, &root.to_string_lossy(), now).is_err());
    assert!(
        save_worktree_setup(&mut checkouts, &root.to_string_lossy(), "replacement", now).is_err()
    );
    assert_eq!(text(&outside.join("include")), ".env\n");
}

#[test]
fn copies_local_files_and_registers_setup_for_a_new_session_worktree() {
    let root = repo("env-session");
    fs::write(root.join(".worktreeinclude"), ".env\n").expect("include");
    fs::write(root.join(".env"), "COPIED=yes").expect("env");
    let registry = Arc::new(Mutex::new(Vec::new()));
    let saved = registry.clone();
    let mut worktrees = WorktreeStore::new(PendingWorktrees::new(
        Vec::new(),
        Box::new(move |entries| {
            *saved.lock().expect("lock") = entries.to_vec();
        }),
    ));
    let created = create_session_worktree(
        &mut worktrees,
        &root.to_string_lossy(),
        "env001",
        None,
        Instant::now(),
    )
    .expect("session worktree");
    assert_eq!(text(&Path::new(&created.path).join(".env")), "COPIED=yes");
    let claimed = worktrees
        .pending
        .claim(&created.path)
        .expect("pending claim");
    assert_eq!(
        dawsha_git::real_path(Path::new(&claimed.repo)).expect("real repo"),
        root
    );
    assert_eq!(registry.lock().expect("lock").len(), 1);
}

#[test]
fn rolls_a_new_session_worktree_back_when_copying_cannot_finish_safely() {
    let root = repo("env-rollback");
    let outside = temp_folder("env-rollback-outside");
    fs::write(root.join(".worktreeinclude"), "config/\n").expect("include");
    fs::write(outside.join(".env"), "outside").expect("outside");
    link_dir(&outside, &root.join("config"));
    let mut worktrees = store();
    let result = create_session_worktree(
        &mut worktrees,
        &root.to_string_lossy(),
        "env004",
        None,
        Instant::now(),
    );
    assert!(result.is_err());
    let folder = PathBuf::from(format!("{}-preset-env004", root.to_string_lossy()));
    assert!(!folder.exists());
    assert_eq!(git(&root, &["branch", "--list", "preset/env004"]), "");
}
