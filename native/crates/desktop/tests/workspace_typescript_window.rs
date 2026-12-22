//! Window messages and the Files view model for approving a project's TypeScript server.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, TabBody, WorkspaceTypescriptStatus};
use dawsha_desktop::settings::Settings;
use iced::window;
use std::fs;
use std::path::Path;

fn app(folder: &str) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = dawsha_desktop::app::Layout::Files;
    app.files.folder = Some(folder.to_string());
    app.files.active = Some(0);
    app.files.tabs.push(OpenTab {
        path: "src/מפתח.ts".to_string(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app
}

fn folder() -> String {
    let path = std::env::temp_dir().join(format!(
        "dawsha-workspace-typescript-window-{}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("temporary project folder is available");
    path.to_string_lossy().into_owned()
}

#[test]
fn a_project_server_status_and_trust_prompt_reach_the_files_window() {
    let folder = folder();
    let mut app = app(&folder);
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptRead(folder.clone())),
    );
    let status = WorkspaceTypescriptStatus {
        path: "C:/work/src/مفتاح/node_modules/typescript/lib/tsserver.js".into(),
        approved: false,
    };

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptLoaded(
            folder.clone(),
            Ok(Some(status.clone())),
        )),
    );
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptPrompt(true)),
    );

    assert_eq!(app.files.workspace_typescript, Some(status));
    assert_eq!(
        app.files.workspace_typescript_prompt.as_deref(),
        Some(folder.as_str())
    );
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
}

#[test]
fn a_slow_typescript_status_read_is_only_started_once_per_folder() {
    let folder = folder();
    let mut app = app(&folder);

    let _first = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptRead(folder.clone())),
    );
    let _second = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptRead(folder.clone())),
    );

    assert_eq!(
        app.files.workspace_typescript_read_pending.as_deref(),
        Some(folder.as_str())
    );
    assert!(app.files.workspace_typescript_checked.is_none());
}

#[test]
fn a_late_project_status_is_ignored_after_switching_folders() {
    let current = folder();
    let mut app = app(&current);
    app.files.folder = Some(format!("{current}-new"));

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptLoaded(
            current,
            Ok(Some(WorkspaceTypescriptStatus {
                path: "C:/old/project/tsserver.js".into(),
                approved: false,
            })),
        )),
    );

    assert!(app.files.workspace_typescript.is_none());
    assert!(app.files.workspace_typescript_checked.is_none());
}

#[test]
fn a_late_restart_result_after_switching_files_does_not_change_the_window() {
    let folder = folder();
    let mut app = app(&folder);
    app.files.language_restart = Some((10, folder.clone(), "src/now.ts".to_string()));
    app.files.tabs[0].path = "src/now.ts".to_string();

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationRestarted(
            9,
            folder,
            "src/old.ts".to_string(),
            Err("late failure".to_string()),
        )),
    );

    assert_eq!(
        app.files.language_restart.as_ref().map(|(id, _, _)| *id),
        Some(10)
    );
    assert!(app.files.notice.is_none());
}

#[test]
fn cancelling_navigation_drops_its_late_answer() {
    let folder = folder();
    let mut app = app(&folder);
    app.files.nav_request_id = Some(77);

    let _ = update(&mut app, Msg::Files(FilesMsg::NavigationCancel));
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationGoLoaded(
            77,
            folder,
            "src/מפתח.ts".to_string(),
            Ok((
                None,
                dawsha_desktop::app::files::nav::NavPanel {
                    title: "Definitions of מפתח".to_string(),
                    rows: Vec::new(),
                    note: "Nothing found.".to_string(),
                },
            )),
        )),
    );

    assert!(app.files.nav_request_id.is_none());
    assert!(app.files.nav_panel.is_none());
    assert!(app.files.notice.is_none());
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
}

#[test]
fn a_navigation_answer_for_older_editor_text_is_discarded() {
    let folder = folder();
    let mut app = app(&folder);
    let path = "src/current.ts";
    app.files.tabs[0].path = path.to_string();
    let changed = EditorDocument::from_bytes(b"const current = 2;", path)
        .expect("temporary editor document loads");
    app.files.editors.insert(path.to_string(), changed);
    app.files.nav_request_id = Some(88);
    app.files.nav_request_text = Some("const current = 1;".to_string());

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationGoLoaded(
            88,
            folder,
            path.to_string(),
            Ok((
                None,
                dawsha_desktop::app::files::nav::NavPanel {
                    title: "Definitions of current".to_string(),
                    rows: Vec::new(),
                    note: "Nothing found.".to_string(),
                },
            )),
        )),
    );

    assert!(app.files.nav_panel.is_none());
    assert!(app.files.nav_request_id.is_none());
}

#[test]
fn an_older_typescript_choice_cannot_replace_the_latest_one() {
    let folder = folder();
    let mut app = app(&folder);
    app.files.workspace_typescript_action = Some((12, folder.clone(), false));
    app.files.workspace_typescript_prompt = Some(folder.clone());

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChanged(
            11,
            folder.clone(),
            Ok((
                Some(WorkspaceTypescriptStatus {
                    path: "C:/project/node_modules/typescript/lib/tsserver.js".into(),
                    approved: true,
                }),
                None,
            )),
        )),
    );

    assert_eq!(
        app.files.workspace_typescript_action,
        Some((12, folder.clone(), false))
    );
    assert_eq!(app.files.workspace_typescript_prompt, Some(folder));
    assert!(app.files.workspace_typescript.is_none());
}

#[test]
fn the_window_queues_no_second_typescript_choice_while_one_is_running() {
    let folder = folder();
    let mut app = app(&folder);

    let _first = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChoose(
            folder.clone(),
            true,
        )),
    );
    let first = app.files.workspace_typescript_action.clone();
    let _second = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChoose(
            folder.clone(),
            false,
        )),
    );

    assert_eq!(app.files.workspace_typescript_action, first);
}

#[test]
fn project_typescript_approval_is_written_and_revoked_in_a_temp_data_file() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-project-typescript-approval-{}",
        std::process::id()
    ));
    let project = root.join("project");
    let data = root.join("data");
    let tsserver = project
        .join("node_modules")
        .join("typescript")
        .join("lib")
        .join("tsserver.js");
    fs::create_dir_all(tsserver.parent().expect("tsserver has a parent"))
        .expect("project folders are created");
    fs::write(&tsserver, "module.exports = {};\n").expect("tsserver fixture is written");
    let store = dawsha_lsp::workspace_typescript::WorkspaceTypescript::new(
        data.join("lsp-workspace-typescript.json"),
    );

    let before = dawsha_desktop::app::files::nav::workspace_typescript_status_with(
        Path::new(&project),
        &store,
    )
    .expect("status is read");
    assert!(before.is_some_and(|status| !status.approved));
    let approved = dawsha_desktop::app::files::nav::choose_workspace_typescript_with(
        Path::new(&project),
        true,
        &store,
    )
    .expect("approval is saved");
    assert!(approved.is_some_and(|status| status.approved));
    let revoked = dawsha_desktop::app::files::nav::choose_workspace_typescript_with(
        Path::new(&project),
        false,
        &store,
    )
    .expect("approval is removed");
    assert!(revoked.is_some_and(|status| !status.approved));
}

#[test]
fn stale_callers_window_result_is_applied_only_to_the_request_folder() {
    let folder = folder();
    let mut app = app(&folder);
    app.files.stale_callers_request = Some((93, folder.clone()));
    let report = dawsha_lsp::stale_callers::StaleReport {
        symbols: Vec::new(),
        scanned: 2,
        stopped_early: false,
        reason: None,
    };

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::StaleCallersLoaded(
            93,
            folder.clone(),
            Ok(report.clone()),
        )),
    );
    assert_eq!(app.files.stale_callers, Some(report.clone()));

    app.files.stale_callers_request = Some((94, format!("{folder}-new")));
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::StaleCallersLoaded(
            93,
            folder,
            Ok(dawsha_lsp::stale_callers::StaleReport {
                symbols: Vec::new(),
                scanned: 99,
                stopped_early: false,
                reason: None,
            }),
        )),
    );

    assert_eq!(
        app.files.stale_callers_request.as_ref().map(|(id, _)| *id),
        Some(94)
    );
    assert_eq!(app.files.stale_callers, Some(report));
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}

#[test]
fn stale_callers_command_opens_the_searchable_files_window() {
    let folder = folder();
    let mut app = app(&folder);
    let _task = update(&mut app, Msg::Files(FilesMsg::StaleCallersRun));
    assert_eq!(
        app.files
            .stale_callers_request
            .as_ref()
            .map(|(_, project)| project.as_str()),
        Some(folder.as_str())
    );
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::StaleCallersSearch("Arabic".into())),
    );
    assert_eq!(app.files.stale_callers_query, "Arabic");
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}

#[test]
fn workspace_typescript_restart_uses_only_an_open_file_from_its_project() {
    let first = folder();
    let second = format!("{first}-other");
    let mut app = app(&first);
    let first_path = "src/Arabic-ملف.ts";
    app.files.tabs[0].path = first_path.to_string();
    app.files.editors.insert(
        first_path.to_string(),
        EditorDocument::from_bytes("const name = 'عربي';".as_bytes(), first_path)
            .expect("an Arabic TypeScript document loads"),
    );
    assert_eq!(
        dawsha_desktop::app::files::navigation::open_typescript_path(&app.files, &first).as_deref(),
        Some(first_path)
    );

    app.files.set_folder(Some(second.clone()));
    assert_eq!(
        dawsha_desktop::app::files::navigation::open_typescript_path(&app.files, &first).as_deref(),
        Some(first_path)
    );
    assert_eq!(
        dawsha_desktop::app::files::navigation::open_typescript_path(&app.files, &second),
        None
    );
}

#[test]
fn csharp_install_completion_updates_the_files_window_and_ignores_old_folders() {
    let folder = folder();
    let mut app = app(&folder);
    app.files.tabs[0].path = "src/Program.cs".into();
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationState(
            Some("No language server".into()),
            true,
        )),
    );
    assert_eq!(
        app.files.language_status.as_deref(),
        Some("No language server")
    );
    assert!(app.files.language_can_install);
    app.files.language_install = Some((101, folder.clone()));
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationInstalled(101, folder.clone(), Ok(()))),
    );
    assert!(app.files.language_install.is_none());
    assert!(app.files.notice.is_none());
    {
        let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    }

    app.files.language_install = Some((102, folder.clone()));
    app.files.folder = Some(format!("{folder}-new"));
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::NavigationInstalled(
            101,
            folder,
            Err("old install failed".into()),
        )),
    );
    assert_eq!(
        app.files.language_install.as_ref().map(|(id, _)| *id),
        Some(102)
    );
    assert!(app.files.notice.is_none());
}
