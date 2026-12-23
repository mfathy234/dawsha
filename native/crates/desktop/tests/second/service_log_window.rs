//! Window message tests for choosing, following, and releasing service log files.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::services_ui::Msg as ServicesMsg;
use dawsha_desktop::settings::Settings;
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
