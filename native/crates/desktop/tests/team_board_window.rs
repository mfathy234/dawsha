//! Window-message tests for the Team Board using a fake provider result.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::team_board_ui::{view_model, BoardProject, TeamBoardData, TeamBoardMsg};
use dawsha_devops::model::{BoardScope, Deployment, ProviderKind, WorkItem};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(1);

fn temporary_folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-team-board-{}-{}",
        std::process::id(),
        NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create isolated board folder");
    folder
}

fn item() -> WorkItem {
    WorkItem {
        id: 731,
        title: "راجع النص العربي".into(),
        state: "Active".into(),
        description: "تفاصيل المهمة".into(),
        criteria: "قبول الترجمة".into(),
        iteration: Some("Product\\Sprint 4".into()),
        item_type: Some("Task".into()),
        url: Some("https://dev.azure.com/example/workitems/731".into()),
        assigned_to: Some("Nour".into()),
        mine: Some(true),
        pull_requests: vec![42],
    }
}

#[test]
fn board_messages_update_scope_projects_deployments_and_item_detail() {
    let folder = temporary_folder();
    let settings = Settings {
        folder: Some(folder.to_string_lossy().into_owned()),
        recent_folders: vec![folder.to_string_lossy().into_owned()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    drop(app::update(&mut app, Msg::SetLayout(Layout::TeamBoard)));

    let loaded = TeamBoardData {
        projects: vec![BoardProject {
            id: "azure:example:Product".into(),
            name: "منتج".into(),
            folder: folder.to_string_lossy().into_owned(),
            provider: ProviderKind::Azure,
            prs: Vec::new(),
            items: vec![item()],
            deployments: vec![Deployment {
                environment: "Production".into(),
                branch: "main".into(),
                status: "Succeeded".into(),
            }],
            error: None,
        }],
        error: None,
        note: None,
    };
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Loaded {
            request: 1,
            scope: BoardScope::Sprint,
            result: Ok(loaded),
        }),
    ));
    assert_eq!(app.layout, Layout::TeamBoard);
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    assert_eq!(model.items.len(), 1);
    assert_eq!(model.items[0].2.title, "راجع النص العربي");
    assert_eq!(model.deployments[0].1.environment, "Production");

    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ItemPersonChanged("unassigned".into())),
    ));
    assert!(view_model(&app.team_board, &[]).items.is_empty());
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ItemPersonChanged("everyone".into())),
    ));
    assert_eq!(view_model(&app.team_board, &[]).items.len(), 1);
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ProjectChanged("azure:example:Product".into())),
    ));
    assert_eq!(view_model(&app.team_board, &[]).projects.len(), 1);
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ProjectChanged(String::new())),
    ));

    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Lookup {
            project_id: "azure:example:Product".into(),
            id: 731,
        }),
    ));
    let detail_request = app.team_board.detail_counter;
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::DetailLoaded {
            request: detail_request,
            project_id: "azure:example:Product".into(),
            id: 731,
            result: Ok(Box::new(item())),
        }),
    ));
    assert_eq!(
        app.team_board.detail.as_ref().map(|work| work.id),
        Some(731)
    );

    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ScopeChanged(BoardScope::Open)),
    ));
    assert_eq!(app.team_board.scope, BoardScope::Open);
    assert!(app.team_board.loading);
    fs::remove_dir_all(folder).expect("remove isolated board folder");
}

#[test]
fn board_ignores_late_scope_results_and_hides_saved_projects() {
    let folder = temporary_folder();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.devops_hidden_project_ids = vec!["hidden".into()];
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::ScopeChanged(BoardScope::Open)),
    ));
    let request = app.team_board.request;
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Loaded {
            request,
            scope: BoardScope::Open,
            result: Ok(TeamBoardData {
                projects: vec![BoardProject {
                    id: "hidden".into(),
                    name: "Hidden project".into(),
                    folder: folder.to_string_lossy().into_owned(),
                    provider: ProviderKind::Azure,
                    prs: Vec::new(),
                    items: Vec::new(),
                    deployments: Vec::new(),
                    error: None,
                }],
                error: None,
                note: None,
            }),
        }),
    ));
    assert!(!app.team_board.loading);
    assert!(
        view_model(&app.team_board, &app.settings.devops_hidden_project_ids)
            .projects
            .is_empty()
    );
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Loaded {
            request: request.saturating_sub(1),
            scope: BoardScope::Sprint,
            result: Ok(TeamBoardData::default()),
        }),
    ));
    assert!(!app.team_board.loading);
    assert!(
        view_model(&app.team_board, &app.settings.devops_hidden_project_ids)
            .projects
            .is_empty()
    );
    fs::remove_dir_all(folder).expect("remove isolated board folder");
}

#[test]
fn a_background_refresh_keeps_the_open_item_and_the_rows_when_it_fails() {
    let folder = temporary_folder();
    let mut app = App::new(None, String::new(), Settings::default());
    let data = TeamBoardData {
        projects: vec![BoardProject {
            id: "p".into(),
            name: "Product".into(),
            folder: folder.to_string_lossy().into_owned(),
            provider: ProviderKind::Azure,
            prs: Vec::new(),
            items: vec![item()],
            deployments: Vec::new(),
            error: None,
        }],
        error: None,
        note: None,
    };
    app.team_board.data = Some(data.clone());
    app.team_board.detail = Some(item());
    app.team_board.expanded = Some(("p".into(), 731));
    drop(app::update(&mut app, Msg::TeamBoard(TeamBoardMsg::Refresh)));
    assert_eq!(
        app.team_board.detail.as_ref().map(|work| work.id),
        Some(731)
    );
    let request = app.team_board.request;
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Loaded {
            request,
            scope: BoardScope::Sprint,
            result: Err("offline".into()),
        }),
    ));
    assert_eq!(app.team_board.data, Some(data.clone()));
    assert_eq!(app.team_board.expanded, Some(("p".into(), 731)));
    assert_eq!(app.team_board.error.as_deref(), Some("offline"));

    let mut broken = data.clone();
    broken.projects[0].items.clear();
    broken.projects[0].error = Some("timed out".into());
    drop(app::update(&mut app, Msg::TeamBoard(TeamBoardMsg::Refresh)));
    let request = app.team_board.request;
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::Loaded {
            request,
            scope: BoardScope::Sprint,
            result: Ok(broken),
        }),
    ));
    let kept = app.team_board.data.as_ref().expect("data");
    assert_eq!(kept.projects[0].items.len(), 1);
    fs::remove_dir_all(folder).expect("remove isolated board folder");
}

#[test]
fn starting_an_item_uses_the_project_id_and_leaves_the_delivery_lists_alone() {
    let mut app = App::new(None, String::new(), Settings::default());
    let project = |id: &str, folder: &str| BoardProject {
        id: id.into(),
        name: "Same name".into(),
        folder: folder.into(),
        provider: ProviderKind::Azure,
        prs: Vec::new(),
        items: vec![item()],
        deployments: Vec::new(),
        error: None,
    };
    app.layout = Layout::TeamBoard;
    app.team_board.data = Some(TeamBoardData {
        projects: vec![project("one", "C:\\one"), project("two", "C:\\two")],
        error: None,
        note: None,
    });
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::StartItem {
            project_id: "two".into(),
            id: 731,
        }),
    ));
    let choice = app.delivery.item_choice.as_ref().expect("agent choice");
    assert_eq!(choice.source.folder, "C:\\two");
    assert!(app.delivery.item_sources.is_empty());
    assert_eq!(app.layout, Layout::TeamBoard);
}
