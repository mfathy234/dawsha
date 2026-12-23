use crate::support::{make_repo, write};
use dawsha_files::list_project;

#[test]
fn a_repository_lists_its_files_and_the_ignored_ones_on_request() {
    let root = make_repo("repo-list");
    write(&root, ".gitignore", "ignored.txt\ngenerated/\n");
    write(&root, "ignored.txt", "secret");
    write(&root, "generated/out.js", "built");
    write(&root, "fresh.txt", "new");
    let folder = root.to_string_lossy().into_owned();
    let listing = list_project(&folder, true).expect("list should run");
    assert!(listing.repo);
    assert!(listing.files.contains(&"fresh.txt".to_string()));
    assert!(!listing.files.contains(&"ignored.txt".to_string()));
    assert_eq!(
        listing.ignored,
        vec!["generated/out.js".to_string(), "ignored.txt".to_string()]
    );
    let hidden = list_project(&folder, false).expect("list should run");
    assert!(hidden.ignored.is_empty());
}
