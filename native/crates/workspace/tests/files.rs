mod common;

#[cfg(unix)]
use common::link_dir;
use common::{make_repo, temp_folder};
use dawsha_workspace::project_files;
use std::fs;

#[test]
fn lists_tracked_and_untracked_files_but_not_ignored_ones() {
    let repo = make_repo("files-list");
    fs::create_dir_all(repo.join("dist")).expect("dist folder");
    fs::write(repo.join("dist").join("bundle.js"), "x").expect("bundle");
    fs::write(repo.join("src").join("new.ts"), "fresh\n").expect("new file");
    let listed = project_files(&repo.to_string_lossy()).expect("files should list");
    assert_eq!(
        listed.files,
        vec![
            ".gitignore",
            "README.md",
            "src/a.ts",
            "src/b.ts",
            "src/new.ts"
        ]
    );
    assert!(!listed.truncated);
    assert!(listed.repo);
    assert_eq!(listed.prefix, "");
}

#[test]
fn lists_a_sub_folder_with_its_prefix() {
    let repo = make_repo("files-sub");
    let listed = project_files(&repo.join("src").to_string_lossy()).expect("files should list");
    assert_eq!(listed.files, vec!["src/a.ts", "src/b.ts"]);
    assert_eq!(listed.prefix, "src");
}

#[cfg(unix)]
#[test]
fn lists_a_project_reached_through_a_symlink() {
    let repo = make_repo("files-link");
    let link = temp_folder("files-link-alias").join("linked");
    link_dir(&repo, &link);
    let listed = project_files(&link.to_string_lossy()).expect("files should list");
    assert_eq!(
        listed.files,
        vec![".gitignore", "README.md", "src/a.ts", "src/b.ts"]
    );
    let sub = project_files(&link.join("src").to_string_lossy()).expect("sub folder should list");
    assert_eq!(sub.files, vec!["src/a.ts", "src/b.ts"]);
}

#[test]
fn walks_a_folder_outside_git_and_skips_node_modules() {
    let folder = temp_folder("files-walk");
    fs::create_dir_all(folder.join("notes")).expect("notes folder");
    fs::create_dir_all(folder.join("node_modules").join("pkg")).expect("modules folder");
    fs::write(folder.join("a.txt"), "x\n").expect("a.txt");
    fs::write(folder.join("notes").join("b.md"), "y\n").expect("b.md");
    fs::write(folder.join("node_modules").join("pkg").join("c.js"), "z").expect("c.js");
    let listed = project_files(&folder.to_string_lossy()).expect("files should list");
    assert_eq!(listed.files, vec!["a.txt", "notes/b.md"]);
    assert!(!listed.repo);
    assert!(!listed.truncated);
}

#[test]
fn refuses_an_empty_project_folder() {
    assert_eq!(project_files("").unwrap_err(), "No project folder.");
}
