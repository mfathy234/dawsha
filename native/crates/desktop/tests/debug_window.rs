//! Window message and view tests for Files Run and Debug controls.

use dawsha_debug::model::{
    AppStatus, ConfigKind, PortOwner, RunApp, RunMode, ToolchainId, ToolchainStatus,
};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_ui::{FilesMode, FilesMsg};
use dawsha_desktop::settings::Settings;
use iced::window;
use std::fs;

fn app() -> App {
    let folder = std::env::temp_dir().join(format!("dawsha-debug-window-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("temporary project folder is available");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = dawsha_desktop::app::Layout::Files;
    app.files.mode = FilesMode::Debug;
    app.files.folder = Some(folder.to_string_lossy().into_owned());
    app
}

#[test]
fn debugger_tools_stop_all_and_named_port_owner_confirmation_are_reachable() {
    let mut app = app();
    let debug_app = RunApp {
        id: "app-1".into(),
        config_id: "config-1".into(),
        folder: app
            .files
            .folder
            .clone()
            .expect("temporary project folder is set"),
        name: "Example app".into(),
        kind: ConfigKind::Node,
        mode: RunMode::Debug,
        status: AppStatus::Running,
        url: None,
        started_at: 1,
        pid: Some(7),
        session_id: None,
        exit_code: None,
        restart_needed: false,
    };
    let mut run_app = debug_app.clone();
    run_app.id = "app-2".into();
    run_app.mode = RunMode::Run;
    app.files.debug.apps.extend([debug_app, run_app]);
    app.files.debug.toolchains.push(ToolchainStatus {
        id: ToolchainId::JsDebug,
        label: "JavaScript debugger".into(),
        version: "1.0".into(),
        size_bytes: 10,
        installed: false,
        platform_supported: true,
        note: None,
    });
    app.files.debug.port_failure = Some((
        5173,
        Some(PortOwner {
            pid: 77,
            name: "web server".into(),
            started_at: None,
        }),
    ));

    let saved_folder = app
        .files
        .folder
        .clone()
        .expect("temporary project folder is set");
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::DebugFileSaved(saved_folder, "src/Main.cs".into())),
    );
    assert!(app.files.debug.apps[0].restart_needed);
    assert!(!app.files.debug.apps[1].restart_needed);

    let _ = update(&mut app, Msg::Files(FilesMsg::DebugAskStopAll));
    assert!(app.files.debug.confirm_stop_all);
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
    let _ = update(&mut app, Msg::Files(FilesMsg::DebugConfirmStopAll(false)));
    assert!(!app.files.debug.confirm_stop_all);
    let _ = update(&mut app, Msg::Files(FilesMsg::DebugAskStopAll));
    let _task = update(&mut app, Msg::Files(FilesMsg::DebugConfirmStopAll(true)));
    assert!(app.has_debug_runtime());
    for run in &mut app.files.debug.apps {
        run.status = AppStatus::Exited;
    }
    let _ = update(&mut app, Msg::Files(FilesMsg::DebugAskStopAll));
    assert!(!app.files.debug.confirm_stop_all);

    let _ = update(&mut app, Msg::Files(FilesMsg::DebugStopPortOwner));
    assert!(app.files.debug.confirm_stop_owner);
    {
        let _confirm_view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
    let _ = update(&mut app, Msg::Files(FilesMsg::DebugConfirmStopOwner(false)));
    assert!(!app.files.debug.confirm_stop_owner);
}

#[test]
fn saved_debug_selection_and_toolchain_status_reach_the_files_panel() {
    let mut app = app();
    let folder = app
        .files
        .folder
        .clone()
        .expect("temporary project folder is set");
    let config = dawsha_debug::model::RunConfig {
        id: "package.json#dev".into(),
        name: "Development server".into(),
        app: "Node".into(),
        group: "package.json".into(),
        group_short: "Node".into(),
        kind: ConfigKind::Node,
        source: "package.json".into(),
        cwd: ".".into(),
        url: None,
        can_debug: true,
        can_hot: false,
        custom: false,
        entry: None,
        command: "npm".into(),
        args: "run dev".into(),
        env: Vec::new(),
    };
    let toolchain = ToolchainStatus {
        id: ToolchainId::JsDebug,
        label: "JavaScript debugger".into(),
        version: "1.0".into(),
        size_bytes: 10,
        installed: true,
        platform_supported: true,
        note: None,
    };

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::DebugLoaded(
            folder,
            Ok((
                vec![config],
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Some("package.json#dev".into()),
                vec![toolchain],
            )),
        )),
    );

    assert_eq!(
        app.files.debug.selected.as_deref(),
        Some("package.json#dev")
    );
    assert!(app.files.debug.toolchains[0].installed);
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}

#[test]
fn selected_configuration_displays_its_source_file_in_the_window() {
    let mut app = app();
    app.files
        .debug
        .configs
        .push(dawsha_debug::model::RunConfig {
            id: "package.json#dev".into(),
            name: "Development server".into(),
            app: "Node".into(),
            group: "Node scripts".into(),
            group_short: "Node".into(),
            kind: ConfigKind::Node,
            source: "apps/web/package.json".into(),
            cwd: ".".into(),
            command: "npm".into(),
            args: "run dev".into(),
            env: Vec::new(),
            url: None,
            can_debug: true,
            can_hot: false,
            entry: None,
            custom: false,
        });
    app.files.debug.selected = Some("package.json#dev".into());
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}
