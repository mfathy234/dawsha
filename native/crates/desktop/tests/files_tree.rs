use dawsha_desktop::files_tree::{child_names, tree_rows, TreeRow};
use std::collections::HashSet;

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

fn open(paths: &[&str]) -> HashSet<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

fn summary(rows: &[TreeRow]) -> Vec<(String, usize, bool, bool)> {
    rows.iter()
        .map(|r| (r.path.clone(), r.depth, r.folder, r.ignored))
        .collect()
}

#[test]
fn folders_come_first_and_closed_folders_hide_their_children() {
    let files = owned(&["b.txt", "a/x.rs", "a/b/y.rs", "é/ملف.txt"]);
    let rows = tree_rows(&files, &[], false, &HashSet::new());
    assert_eq!(
        summary(&rows),
        vec![
            ("a".to_string(), 0, true, false),
            ("é".to_string(), 0, true, false),
            ("b.txt".to_string(), 0, false, false),
        ]
    );
}

#[test]
fn opened_folders_show_their_children_folders_first() {
    let files = owned(&["b.txt", "a/x.rs", "a/b/y.rs"]);
    let rows = tree_rows(&files, &[], false, &open(&["a"]));
    assert_eq!(
        summary(&rows),
        vec![
            ("a".to_string(), 0, true, false),
            ("a/b".to_string(), 1, true, false),
            ("a/x.rs".to_string(), 1, false, false),
            ("b.txt".to_string(), 0, false, false),
        ]
    );
}

#[test]
fn nested_open_folders_reach_the_deepest_files() {
    let files = owned(&["a/b/y.rs"]);
    let rows = tree_rows(&files, &[], false, &open(&["a", "a/b"]));
    assert_eq!(rows.last().map(|r| r.path.as_str()), Some("a/b/y.rs"));
    assert_eq!(rows.last().map(|r| r.depth), Some(2));
    assert_eq!(rows.last().map(|r| r.name.as_str()), Some("y.rs"));
}

#[test]
fn ignored_files_are_hidden_unless_asked_for() {
    let files = owned(&["src/main.rs"]);
    let ignored = owned(&["build/out.js", ".env"]);
    let hidden = tree_rows(&files, &ignored, false, &HashSet::new());
    assert!(hidden.iter().all(|r| r.path != "build" && r.path != ".env"));

    let shown = tree_rows(&files, &ignored, true, &HashSet::new());
    assert_eq!(
        summary(&shown),
        vec![
            ("build".to_string(), 0, true, true),
            ("src".to_string(), 0, true, false),
            (".env".to_string(), 0, false, true),
        ]
    );
}

#[test]
fn arabic_and_spaced_names_are_kept_whole() {
    let files = owned(&["مشروع/ملف نص.txt"]);
    let rows = tree_rows(&files, &[], false, &open(&["مشروع"]));
    assert_eq!(rows[0].name, "مشروع");
    assert_eq!(rows[1].name, "ملف نص.txt");
    assert_eq!(rows[1].depth, 1);
}

#[test]
fn windows_style_drive_names_are_not_split_as_folders() {
    let files = owned(&["C:readme.md"]);
    let rows = tree_rows(&files, &[], false, &HashSet::new());
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].folder);
}

#[test]
fn an_empty_project_has_no_rows() {
    assert!(tree_rows(&[], &[], true, &HashSet::new()).is_empty());
}

#[test]
fn child_names_list_files_and_folders_of_one_folder() {
    let files = owned(&["src/a.rs", "src/deep/b.rs", "top.md"]);
    let ignored = owned(&["src/out.log"]);
    let mut names = child_names(&files, &ignored, "src");
    names.sort();
    assert_eq!(names, vec!["a.rs", "deep", "out.log"]);
    assert_eq!(child_names(&files, &ignored, ""), vec!["src", "top.md"]);
}

#[test]
fn child_paths_and_folder_checks_follow_the_listing() {
    use dawsha_desktop::files_tree::{child_path, is_folder};
    assert_eq!(child_path("", "a.txt"), "a.txt");
    assert_eq!(child_path("src", "lib.rs"), "src/lib.rs");
    let files = owned(&["src/lib.rs", "srcs.txt"]);
    assert!(is_folder(&files, &[], "src"));
    assert!(!is_folder(&files, &[], "srcs.txt"));
    assert!(!is_folder(&files, &[], "sr"));
}
