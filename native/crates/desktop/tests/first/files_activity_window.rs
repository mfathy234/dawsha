//! The inspector's Activity tab: the file's commits, a failed read with its retry, late answers.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesInspectorTab, FilesMsg, HistoryRequest, OpenTab, TabBody};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("dawsha-activity-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).expect("temporary folder is available");
    folder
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
