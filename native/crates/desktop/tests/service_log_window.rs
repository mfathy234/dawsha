//! Window message tests for choosing, following, and releasing service log files.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::files_ui::{FileCommit, FilesMsg, OpenTab, TabBody};
use dawsha_desktop::services_ui::Msg as ServicesMsg;
use dawsha_desktop::settings::Settings;
use dawsha_services::process_activity::ProcessActivity;
use dawsha_services::service_log_files::LogChunk;
use iced::window;
use std::fs;

fn app(test_name: &str) -> (App, std::path::PathBuf) {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-service-log-window-{}-{test_name}",
        std::process::id(),
    ));
    fs::create_dir_all(&folder).expect("temporary folder is available");
    let path = folder.join("service.log");
    fs::write(&path, "old line\nمرحبا service\n").expect("temporary log is written");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Services;
    (app, path)
}

#[test]
fn selected_service_log_is_followed_shown_and_released_through_the_window() {
    let (mut app, path) = app("selected");
    let owner = std::process::id();
    let (request_id, pid, port) = (1, owner, 4321);
    app.services.service_log_request = Some((request_id, pid, port));
    let selected = app
        .services
        .runtime
        .select_service_log(owner, &path.to_string_lossy())
        .expect("the picked temp log is registered");

    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::ServiceLogSelected {
            request_id,
            owner,
            pid,
            port,
            result: Ok(Some(selected.clone())),
        }),
    );
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::ServiceLogRead {
            id: selected.id.clone(),
            result: Ok(LogChunk {
                output: "مرحبا service\nnext request\n".into(),
                offset: 40,
                reset: true,
            }),
        }),
    );
    let shown = app.services.service_log.as_ref().expect("log is shown");
    assert_eq!(shown.name, "service.log");
    assert!(shown.output.contains("مرحبا service"));
    assert_eq!(shown.offset, Some(40));
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    let _task = update(&mut app, Msg::Services(ServicesMsg::ReleaseServiceLog));
    assert!(app.services.service_log.is_none());
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn stale_service_log_selection_is_ignored_and_released() {
    let (mut app, path) = app("stale");
    let owner = std::process::id();
    let selected = app
        .services
        .runtime
        .select_service_log(owner, &path.to_string_lossy())
        .expect("the picked temp log is registered");
    app.services.service_log_request = Some((2, owner, 4321));

    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::ServiceLogSelected {
            request_id: 1,
            owner,
            pid: owner,
            port: 4321,
            result: Ok(Some(selected.clone())),
        }),
    );
    assert!(app.services.service_log.is_none());
    assert!(app
        .services
        .runtime
        .read_service_log(owner, &selected.id, None)
        .is_err());
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn process_activity_result_is_applied_only_to_its_selected_performance_item() {
    let (mut app, path) = app("activity");
    app.services.perf_selected = Some("service-1".into());
    let process = ProcessActivity {
        tab_id: "service-1".into(),
        pid: 701,
        name: "dotnet".into(),
        parent_pid: Some(700),
        started_at: Some(1234),
        alive: true,
        memory_bytes: 2_097_152.0,
    };
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::PerfActivityLoaded {
            key: "old-service".into(),
            result: Ok(vec![process.clone()]),
        }),
    );
    assert!(app.services.process_activity.is_none());
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::PerfActivityLoaded {
            key: "service-1".into(),
            result: Ok(vec![process]),
        }),
    );
    assert_eq!(
        app.services
            .process_activity
            .as_ref()
            .map(|(key, rows)| (key.as_str(), rows.as_ref().map(Vec::len))),
        Some(("service-1", Ok(1)))
    );
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn process_activity_uses_the_real_native_process_table_for_this_test_process() {
    let (app, path) = app("process-reader");
    let rows = dawsha_services::process_table::read_native_table()
        .expect("the native process table can read its test process");
    let self_row = rows
        .iter()
        .find(|row| row.pid == std::process::id())
        .expect("the test process is present in the process table");
    let started_at = self_row
        .started_at
        .expect("the test process has a start time");
    let activity = app
        .services
        .runtime
        .process_activity("test-process", self_row.pid, started_at)
        .expect("process activity can read the native process table");
    assert!(activity.iter().any(|row| row.pid == std::process::id()));
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn chosen_run_configuration_replaces_discovery_and_ignores_old_folder_results() {
    let (mut app, path) = app("config");
    let folder = path
        .parent()
        .expect("temporary project folder exists")
        .to_path_buf();
    fs::write(
        folder.join("package.json"),
        r#"{"name":"window-test","scripts":{"start":"node server.js"}}"#,
    )
    .expect("temporary package configuration is written");
    fs::write(folder.join("server.js"), "console.log('ok')").expect("entry file is written");
    let config_path = folder.join("package.json");
    let folder_text = folder.to_string_lossy().into_owned();
    app.services.folder = Some(folder_text.clone());
    app.services.config_request = 3;
    let discovered = app
        .services
        .runtime
        .discover_with_config(&folder_text, Some(&config_path.to_string_lossy()))
        .expect("the selected configuration is inside the project");

    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::ConfigChosen {
            request_id: 2,
            folder: folder_text.clone(),
            result: Ok(Some(discovered.clone())),
        }),
    );
    assert!(app.services.discovered.is_none());
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::ConfigChosen {
            request_id: 3,
            folder: folder_text,
            result: Ok(Some(discovered)),
        }),
    );
    assert!(app.services.discovered.is_some());
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn file_history_result_is_rendered_only_for_the_active_file() {
    let (mut app, path) = app("file-history-window");
    app.layout = Layout::Files;
    let folder = path
        .parent()
        .expect("temporary project folder exists")
        .to_string_lossy()
        .into_owned();
    app.settings.folder = Some(folder.clone());
    app.files.folder = Some(folder.clone());
    app.files.tabs.push(OpenTab {
        path: "service.log".into(),
        body: TabBody::Loading,
        line: None,
    });
    app.files.active = Some(0);
    app.files.file_log_request = Some((folder.clone(), "service.log".into()));
    let commit = FileCommit {
        hash: "0123456789abcdef".into(),
        short: "0123456".into(),
        author: "Arabic author".into(),
        at: 1_800_000_000_000,
        subject: "إضافة سجل".into(),
    };
    let _task = update(
        &mut app,
        Msg::Files(FilesMsg::FileLogRead {
            folder: folder.clone(),
            path: "old.txt".into(),
            result: Ok(vec![commit.clone()]),
        }),
    );
    assert!(app.files.file_log.is_none());
    let _task = update(
        &mut app,
        Msg::Files(FilesMsg::FileLogRead {
            folder: folder.clone(),
            path: "service.log".into(),
            result: Ok(vec![commit]),
        }),
    );
    assert_eq!(
        app.files
            .file_log
            .as_ref()
            .map(|(_, path, result)| (path.as_str(), result.as_ref().map(Vec::len))),
        Some(("service.log", Ok(1)))
    );
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn file_activity_opens_loads_errors_retries_and_ignores_closed_results() {
    let (mut app, path) = app("file-activity");
    app.layout = Layout::Files;
    let folder = path
        .parent()
        .expect("temporary project folder exists")
        .to_string_lossy()
        .into_owned();
    app.settings.folder = Some(folder.clone());
    app.files.folder = Some(folder.clone());
    app.files.tabs.push(OpenTab {
        path: "service.log".into(),
        body: TabBody::Loading,
        line: None,
    });
    app.files.active = Some(0);

    let _task = update(&mut app, Msg::Files(FilesMsg::ActivityOpen(true)));
    assert!(app.files.activity_open);
    assert_eq!(
        app.files.file_log_request,
        Some((folder.clone(), "service.log".into()))
    );
    let _tick = update(&mut app, Msg::Tick);
    assert_eq!(
        app.files.file_log_request,
        Some((folder.clone(), "service.log".into()))
    );
    {
        let _loading_view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    let _task = update(
        &mut app,
        Msg::Files(FilesMsg::FileLogRead {
            folder: folder.clone(),
            path: "service.log".into(),
            result: Err("This folder is not a Git repository.".into()),
        }),
    );
    assert!(app
        .files
        .file_log
        .as_ref()
        .is_some_and(|(_, _, result)| result.is_err()));
    {
        let _error_view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    let _retry = update(&mut app, Msg::Files(FilesMsg::ActivityRetry));
    assert!(app.files.activity_open);
    assert_eq!(
        app.files.file_log_request,
        Some((folder.clone(), "service.log".into()))
    );
    assert!(app.files.file_log.is_none());
    {
        let _retry_view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    let _task = update(&mut app, Msg::Files(FilesMsg::ActivityOpen(false)));
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::FileLogRead {
            folder,
            path: "service.log".into(),
            result: Ok(Vec::new()),
        }),
    );
    assert!(!app.files.activity_open);
    assert!(app.files.file_log.is_none());
    fs::remove_file(path).expect("temporary log is removed");
}

#[test]
fn file_history_reader_runs_git_in_a_temp_repository_and_rejects_escape_paths() {
    let folder =
        std::env::temp_dir().join(format!("dawsha-file-history-git-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("temporary Git folder is available");
    fs::write(folder.join("file.txt"), "hello").expect("test file is written");
    for args in [
        vec!["init"],
        vec!["config", "user.name", "Test User"],
        vec!["config", "user.email", "test@example.invalid"],
        vec!["add", "--", "file.txt"],
        vec!["commit", "-m", "first file history"],
    ] {
        dawsha_git::run_git(&folder, &args, dawsha_git::QUICK_TIMEOUT)
            .expect("temporary Git command succeeds");
    }
    let folder_text = folder.to_string_lossy().into_owned();
    let commits = dawsha_desktop::app::files::read_file_history(&folder_text, "file.txt")
        .expect("file history is read from the temporary repository");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, "first file history");
    assert!(dawsha_desktop::app::files::read_file_history(&folder_text, "../file.txt").is_err());
    fs::remove_dir_all(folder).expect("temporary Git folder is removed");
}
