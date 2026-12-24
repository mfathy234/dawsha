use crate::support::{git, temp_folder};
use dawsha_git::{external_folders, linked_repos, ProjectFolder};
use std::fs;
use std::path::Path;

fn init(folder: &Path) {
    fs::create_dir_all(folder).expect("folder");
    git(folder, &["init", "-q", "-b", "main"]);
}

#[test]
fn offers_a_repository_only_when_a_configured_project_accepts_it_and_never_the_current_project() {
    let root = temp_folder("linked-offer");
    let (mine, other, stranger) = (root.join("mine"), root.join("other"), root.join("stranger"));
    for folder in [&mine, &other, &stranger] {
        init(folder);
    }
    fs::create_dir_all(other.join("src")).expect("src");
    let projects = [
        ProjectFolder {
            id: "mine".into(),
            folder: mine.to_string_lossy().into_owned(),
        },
        ProjectFolder {
            id: "other".into(),
            folder: other.to_string_lossy().into_owned(),
        },
    ];
    let folders = vec![
        other.join("src").to_string_lossy().into_owned(),
        stranger.to_string_lossy().into_owned(),
        mine.to_string_lossy().into_owned(),
        "relative/path".to_string(),
        String::new(),
    ];
    let found = linked_repos(&projects, "mine", &folders);
    let summary: Vec<(String, Option<String>)> = found
        .iter()
        .map(|repo| (repo.name.clone(), repo.project_id.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("other".to_string(), Some("other".to_string())),
            ("stranger".to_string(), None)
        ]
    );
}

#[test]
fn lists_the_folders_of_files_outside_the_project_most_touched_first() {
    let paths: Vec<String> = [
        "C:/Work/Keycloak/src/A.cs",
        "C:/Work/Keycloak/src/B.cs",
        "C:/Work/Pkgs/x.cs",
        "C:/Work/Keycloak/src/C.cs",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        external_folders(&paths, "C:\\Work\\Microtec_ERP", &[]),
        vec!["C:/Work/Keycloak/src", "C:/Work/Pkgs"]
    );
}

#[test]
fn does_not_treat_a_sibling_with_the_same_prefix_as_inside() {
    let paths = vec!["C:/Work/Microtec_ERP_Tools/a.ts".to_string()];
    assert_eq!(
        external_folders(&paths, "C:\\Work\\Microtec_ERP", &[]),
        vec!["C:/Work/Microtec_ERP_Tools"]
    );
}
