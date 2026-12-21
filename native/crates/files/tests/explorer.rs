mod common;

use common::{temp_folder, write};
use dawsha_files::{
    cap_paths, create_entry, existing_entry, list_project, move_entry, probe_paths, EntryKind,
    PROBE_MAX_PATHS,
};
use std::fs;

fn folder_text(root: &std::path::Path) -> String {
    root.to_string_lossy().into_owned()
}

#[test]
fn creates_a_file_and_a_folder_and_refuses_an_existing_name() {
    let root = temp_folder("explorer-create");
    let text = folder_text(&root);
    assert_eq!(create_entry(&text, "src", EntryKind::Folder), Ok(()));
    assert_eq!(create_entry(&text, "src/main.ts", EntryKind::File), Ok(()));
    assert!(root.join("src").join("main.ts").is_file());
    assert_eq!(
        create_entry(&text, "src/main.ts", EntryKind::File),
        Err("main.ts already exists here.".to_string())
    );
    assert_eq!(
        create_entry(&text, "missing/file.txt", EntryKind::File),
        Err("The folder does not exist.".to_string())
    );
}

#[test]
fn creates_entries_with_arabic_names() {
    let root = temp_folder("explorer-arabic");
    let text = folder_text(&root);
    assert_eq!(create_entry(&text, "مجلد", EntryKind::Folder), Ok(()));
    assert!(root.join("مجلد").is_dir());
}

#[test]
fn refuses_paths_that_leave_the_project_or_touch_git() {
    let root = temp_folder("explorer-refuse");
    let text = folder_text(&root);
    assert_eq!(
        create_entry(&text, "../escape.txt", EntryKind::File),
        Err("Invalid path.".to_string())
    );
    assert_eq!(
        create_entry(&text, "/abs.txt", EntryKind::File),
        Err("Invalid path.".to_string())
    );
    assert_eq!(
        create_entry(&text, "a\\b.txt", EntryKind::File),
        Err("Invalid path.".to_string())
    );
    assert_eq!(
        create_entry(&text, ".git/config", EntryKind::File),
        Err("Invalid path.".to_string())
    );
    assert!(create_entry(&text, "", EntryKind::File).is_err());
}

#[test]
fn refuses_a_file_as_a_parent() {
    let root = temp_folder("explorer-parent-file");
    write(&root, "plain.txt", "x");
    let text = folder_text(&root);
    assert_eq!(
        create_entry(&text, "plain.txt/child.txt", EntryKind::File),
        Err("The folder does not exist.".to_string())
    );
}

#[test]
fn moves_and_renames_without_overwriting() {
    let root = temp_folder("explorer-move");
    write(&root, "a.txt", "one");
    write(&root, "b.txt", "two");
    write(&root, "docs/keep.txt", "keep");
    let text = folder_text(&root);
    assert_eq!(
        move_entry(&text, "a.txt", "b.txt"),
        Err("b.txt already exists here.".to_string())
    );
    assert_eq!(move_entry(&text, "a.txt", "docs/a.txt"), Ok(()));
    assert!(root.join("docs").join("a.txt").is_file());
    assert_eq!(
        move_entry(&text, "b.txt", "b.txt"),
        Err("It is already there.".to_string())
    );
}

#[test]
fn renames_case_only_and_refuses_folder_into_itself() {
    let root = temp_folder("explorer-case");
    write(&root, "Notes.md", "x");
    write(&root, "docs/inner.md", "y");
    let text = folder_text(&root);
    assert_eq!(move_entry(&text, "Notes.md", "notes.md"), Ok(()));
    assert!(root.join("notes.md").is_file());
    assert_eq!(
        move_entry(&text, "docs", "docs/sub"),
        Err("A folder cannot be moved into itself.".to_string())
    );
}

#[test]
fn missing_source_reports_that_it_no_longer_exists() {
    let root = temp_folder("explorer-missing");
    let text = folder_text(&root);
    assert_eq!(
        move_entry(&text, "ghost.txt", "other.txt"),
        Err("ghost.txt no longer exists.".to_string())
    );
    assert!(existing_entry(&text, "ghost.txt").is_err());
}

#[cfg(unix)]
#[test]
fn refuses_to_walk_through_a_symbolic_link() {
    use std::os::unix::fs::symlink;
    let root = temp_folder("explorer-link");
    let outside = temp_folder("explorer-link-outside");
    write(&outside, "secret.txt", "x");
    symlink(&outside, root.join("linked")).expect("symlink");
    let text = folder_text(&root);
    assert_eq!(
        create_entry(&text, "linked/new.txt", EntryKind::File),
        Err("Cannot go through a symbolic link.".to_string())
    );
    assert!(existing_entry(&text, "linked/secret.txt").is_err());
}

#[test]
fn probe_reports_kinds_and_missing_paths() {
    let root = temp_folder("explorer-probe");
    write(&root, "a.txt", "x");
    fs::create_dir_all(root.join("dir")).expect("dir");
    let text = folder_text(&root);
    let paths = vec![
        "a.txt".to_string(),
        "dir".to_string(),
        "gone.txt".to_string(),
        "../outside".to_string(),
    ];
    let found = probe_paths(&text, &paths).expect("probe should run");
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].kind, Some(EntryKind::File));
    assert_eq!(found[1].kind, Some(EntryKind::Folder));
    assert_eq!(found[2].kind, None);
    assert!(found.iter().all(|entry| !entry.ignored));
}

#[test]
fn probe_refuses_too_many_paths() {
    let root = temp_folder("explorer-probe-limit");
    let paths = vec!["a".to_string(); PROBE_MAX_PATHS + 1];
    assert_eq!(
        probe_paths(&folder_text(&root), &paths),
        Err("Invalid request.".to_string())
    );
}

#[test]
fn lists_a_plain_folder_without_git_and_skips_nothing_tracked() {
    let root = temp_folder("explorer-list");
    write(&root, "src/app.ts", "x");
    write(&root, "readme.md", "y");
    let listing = list_project(&folder_text(&root), true).expect("list should run");
    assert_eq!(
        listing.files,
        vec!["readme.md".to_string(), "src/app.ts".to_string()]
    );
    assert!(!listing.repo);
    assert!(listing.ignored.is_empty());
    assert!(!listing.truncated);
}

#[test]
fn caps_paths_to_the_byte_budget() {
    let paths: Vec<String> = (0..10).map(|i| format!("file-{i:02}.txt")).collect();
    let (kept, dropped) = cap_paths(&paths, 2 * (paths[0].encode_utf16().count() * 2 + 8) + 1);
    assert_eq!(kept.len(), 2);
    assert_eq!(dropped, 8);
    let (all, none) = cap_paths(&paths, 1_000_000);
    assert_eq!(all.len(), 10);
    assert_eq!(none, 0);
}

#[cfg(windows)]
#[test]
fn refuses_to_walk_through_a_junction() {
    let root = temp_folder("explorer-junction");
    let outside = temp_folder("explorer-junction-outside");
    write(&outside, "secret.txt", "x");
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(root.join("linked"))
        .arg(&outside)
        .status()
        .expect("cmd should run");
    assert!(status.success(), "mklink /J should create a junction");
    let text = folder_text(&root);
    assert_eq!(
        create_entry(&text, "linked/new.txt", EntryKind::File),
        Err("Cannot go through a symbolic link.".to_string())
    );
    assert!(existing_entry(&text, "linked/secret.txt").is_err());
}
