mod common;

use common::{git, temp_folder};
use dawsha_git::{
    dedupe_roots, external_folders, folder_name, is_absolute_path, linked_repos, ProjectFolder,
};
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
fn returns_nothing_for_bad_input() {
    assert!(linked_repos(&[], "x", &["relative".to_string()]).is_empty());
    assert!(linked_repos(&[], "x", &[]).is_empty());
}

#[test]
fn stops_at_eight_repositories() {
    let root = temp_folder("linked-cap");
    let folders: Vec<String> = (0..10)
        .map(|index| {
            let folder = root.join(format!("repo{index}"));
            init(&folder);
            folder.to_string_lossy().into_owned()
        })
        .collect();
    assert_eq!(linked_repos(&[], "x", &folders).len(), 8);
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
fn ignores_the_project_its_checkouts_relative_paths_and_other_noise() {
    let paths: Vec<String> = [
        "c:/work/microtec_erp/a.ts",
        "C:/Work/erp-wt/b.ts",
        "src/rel.ts",
        "",
        "~/x",
    ]
    .map(String::from)
    .to_vec();
    assert!(external_folders(
        &paths,
        "C:\\Work\\Microtec_ERP",
        &["C:\\Work\\erp-wt".to_string()]
    )
    .is_empty());
}

#[test]
fn does_not_treat_a_sibling_with_the_same_prefix_as_inside() {
    let paths = vec!["C:/Work/Microtec_ERP_Tools/a.ts".to_string()];
    assert_eq!(
        external_folders(&paths, "C:\\Work\\Microtec_ERP", &[]),
        vec!["C:/Work/Microtec_ERP_Tools"]
    );
}

#[test]
fn understands_posix_and_unc_paths() {
    assert!(is_absolute_path("/home/a"));
    assert!(is_absolute_path("\\\\server\\share\\a"));
    assert!(is_absolute_path("C:\\Users\\me"));
    assert!(!is_absolute_path("a/b"));
    assert!(!is_absolute_path("C:relative"));
    assert_eq!(
        external_folders(&["/home/me/other/a.ts".to_string()], "/home/me/proj", &[]),
        vec!["/home/me/other"]
    );
}

#[test]
fn drops_repeats_regardless_of_case_and_separator() {
    assert_eq!(
        dedupe_roots(&[
            "C:\\A\\B".to_string(),
            "c:/a/b".to_string(),
            "C:/A/C".to_string()
        ]),
        vec!["C:\\A\\B".to_string(), "C:/A/C".to_string()]
    );
}

#[test]
fn names_a_folder_by_its_last_part() {
    assert_eq!(folder_name("C:\\Work\\Keycloak\\"), "Keycloak");
    assert_eq!(folder_name("/"), "/");
}
