#[cfg(unix)]
use crate::common::link_dir;
use crate::common::make_repo;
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
