use dawsha_desktop::files_tree::{tree_rows, TreeRow};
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
