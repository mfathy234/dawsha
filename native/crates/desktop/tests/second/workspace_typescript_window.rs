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
