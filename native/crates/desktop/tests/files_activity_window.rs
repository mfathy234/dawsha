//! The inspector's Activity tab: the file's commits, a failed read with its retry, late answers.

use dawsha_desktop::app::files::history::commit_versions;
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesInspectorTab, FilesMsg, HistoryRequest, OpenTab, TabBody};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("dawsha-activity-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).expect("temporary folder is available");
    folder
}

fn git(folder: &Path, args: &[&str]) {
    dawsha_git::run_git(folder, args, dawsha_git::QUICK_TIMEOUT).expect("temporary Git command");
}

fn repository(name: &str) -> PathBuf {
    let folder = temp(name);
    git(&folder, &["init"]);
    git(&folder, &["config", "user.name", "Test User"]);
    git(&folder, &["config", "user.email", "test@example.invalid"]);
    fs::write(folder.join("file.txt"), "hello").expect("test file is written");
    folder
}

fn commit(folder: &Path, subject: &str) {
    git(folder, &["add", "--", "file.txt"]);
    git(folder, &["commit", "-m", subject]);
}

#[test]
fn commits_come_from_git_and_a_folder_without_them_has_none() {
    let folder = repository("commits");
    let text = folder.to_string_lossy().into_owned();
    assert_eq!(commit_versions(&text, "file.txt"), Ok(Vec::new()));
    commit(&folder, "إضافة سجل");
    let versions = commit_versions(&text, "file.txt").expect("history is read");
    assert_eq!(versions.len(), 1);
    assert!(versions[0]
        .label
        .as_deref()
        .is_some_and(|label| label.ends_with("إضافة سجل")));
    assert_eq!(versions[0].by.as_deref(), Some("Test User"));
    let store = dawsha_files::HistoryStore::new(folder.join("store"));
    let read = dawsha_files::history_read(&store, &text, "file.txt", &versions[0].id);
    assert_eq!(read.as_deref(), Ok("hello"));
    assert!(commit_versions(&text, "../file.txt").is_err());

    let plain = temp("plain");
    fs::write(plain.join("file.txt"), "hello").expect("test file is written");
    assert_eq!(
        commit_versions(&plain.to_string_lossy(), "file.txt"),
        Ok(Vec::new())
    );
    let _ = fs::remove_dir_all(folder);
    let _ = fs::remove_dir_all(plain);
}

#[test]
fn a_damaged_repository_is_an_error_not_an_empty_list() {
    let folder = repository("damaged");
    commit(&folder, "first");
    let tree = dawsha_git::run_git(
        &folder,
        &["rev-parse", "HEAD^{tree}"],
        dawsha_git::QUICK_TIMEOUT,
    )
    .expect("tree id is read");
    let tree = String::from_utf8_lossy(&tree.stdout).trim().to_string();
    let (dir, file) = tree.split_at_checked(2).expect("a full object id");
    let object = folder.join(".git").join("objects").join(dir).join(file);
    let mut access = fs::metadata(&object).expect("loose object").permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    access.set_readonly(false);
    fs::set_permissions(&object, access).expect("object can be removed");
    fs::remove_file(&object).expect("object is removed");
    assert!(commit_versions(&folder.to_string_lossy(), "file.txt").is_err());
    let _ = fs::remove_dir_all(folder);
}

fn open(app: &mut App, path: &str) {
    app.files.tabs.push(OpenTab {
        path: path.into(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(app.files.tabs.len() - 1);
}

#[test]
fn the_activity_tab_reads_the_open_file_and_offers_a_retry() {
    let folder = temp("tab");
    let text = folder.to_string_lossy().into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Files;
    app.settings.folder = Some(text.clone());
    app.files.folder = Some(text.clone());
    open(&mut app, "one.txt");

    let _task = update(
        &mut app,
        Msg::Files(FilesMsg::InspectorSelect(FilesInspectorTab::Activity)),
    );
    let asked: HistoryRequest = app.files.history.list_request.clone().expect("asked");
    assert_eq!(asked.path, "one.txt");
    let _tick = update(&mut app, Msg::Tick);
    assert_eq!(app.files.history.list_request.as_ref(), Some(&asked));

    let failed = |request: HistoryRequest| {
        Msg::Files(FilesMsg::HistoryCommitsFailed(
            request,
            Vec::new(),
            "Git could not read the history.".into(),
        ))
    };
    let _task = update(&mut app, failed(asked.clone()));
    assert_eq!(
        app.files.history.commits_error.as_deref(),
        Some("Git could not read the history.")
    );
    assert!(app.files.history.list_request.is_none());

    let _retry = update(&mut app, Msg::Files(FilesMsg::HistoryRefresh));
    let again = app.files.history.list_request.clone().expect("asked again");
    assert_ne!(again.number, asked.number);

    open(&mut app, "two.txt");
    let _tick = update(&mut app, Msg::Tick);
    let next = app.files.history.list_request.clone().expect("follows");
    assert_eq!(next.path, "two.txt");
    let _late = update(&mut app, failed(again));
    assert_eq!(app.files.history.list_request.as_ref(), Some(&next));
    let _ = fs::remove_dir_all(folder);
}
