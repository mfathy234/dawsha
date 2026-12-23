//! The sidebar's words, order, groups and rows, as the Electron app has them.
use dawsha_desktop::frame::project::Sort;
use dawsha_desktop::settings::{self, Settings};

#[test]
fn the_sidebar_is_kept_between_starts_with_electrons_keys() {
    let mut settings = Settings::default();
    settings.sidebar.add_folder("C:\\w\\مشروع");
    settings.sidebar.add_folder("c:/w/مشروع/");
    settings.sidebar.sort = Sort::Manual;
    settings.sidebar.hide_empty = true;
    settings.sidebar.collapsed = true;
    let id = settings.sidebar.projects[0].id.clone();
    settings.sidebar.toggle_fold(&id);
    assert_eq!(settings.sidebar.projects.len(), 1);
    let text = settings::to_json(&settings);
    for key in [
        "sidebarSort",
        "sidebarHideEmpty",
        "foldedProjects",
        "sidebarCollapsed",
    ] {
        assert!(text.contains(key), "{key}");
    }
    let (read, warnings) = settings::parse(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read.sidebar, settings.sidebar);
}

#[test]
fn an_older_settings_file_lists_its_folders_as_projects() {
    let (read, _) = settings::parse(r#"{"folder":"C:\\w\\a","recentFolders":["C:\\w\\b"]}"#);
    let names: Vec<&str> = read
        .sidebar
        .projects
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
}
