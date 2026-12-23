use crate::support::{temp_folder, write};
use dawsha_files::{create_entry, existing_entry, list_project, move_entry, EntryKind};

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
