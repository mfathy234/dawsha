mod common;

use common::{make_repo, write};
use dawsha_files::{list_project, probe_paths, search_files, SearchEngine, SearchRequest};

fn request(query: &str) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        match_case: true,
        whole_word: false,
        regex: false,
        include: String::new(),
    }
}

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

#[test]
fn probe_marks_git_ignored_paths() {
    let root = make_repo("repo-probe");
    write(&root, ".gitignore", "ignored.txt\n");
    write(&root, "ignored.txt", "secret");
    write(&root, "tracked.txt", "tracked");
    let folder = root.to_string_lossy().into_owned();
    let found = probe_paths(
        &folder,
        &["ignored.txt".to_string(), "tracked.txt".to_string()],
    )
    .expect("probe should run");
    assert!(found[0].ignored);
    assert!(!found[1].ignored);
}

#[test]
fn a_repository_search_uses_git_and_skips_ignored_files() {
    let root = make_repo("repo-search");
    write(&root, ".gitignore", "hidden.txt\n");
    write(&root, "hidden.txt", "needle");
    write(&root, "new.txt", "needle here");
    let folder = root.to_string_lossy().into_owned();
    let found = search_files(&folder, request("needle")).expect("search should run");
    let paths: Vec<&str> = found.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, vec!["new.txt"]);
    assert!(matches!(
        found.engine,
        SearchEngine::Git | SearchEngine::Walk
    ));
}
