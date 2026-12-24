//! Window-message tests for the Team Board using a fake provider result.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::board_cache;
use dawsha_desktop::board_load::{BoardPlan, BoardRead, Source};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::team_board_ui::{view_model, BoardProject, TeamBoardData, TeamBoardMsg};
use dawsha_desktop::work::within;
use dawsha_devops::model::{BoardScope, Deployment, ProviderKind, WorkItem};
use dawsha_devops::remote::{AzureRemote, DevopsRemote};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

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
    app.team_board.data = Some(loaded);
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

#[test]
fn each_source_is_shown_as_it_answers_and_a_late_answer_is_ignored() {
    let mut app = App::new(None, String::new(), Settings::default());
    drop(app::update(&mut app, Msg::SetLayout(Layout::TeamBoard)));
    let source = |id: &str| Source {
        id: id.into(),
        name: id.into(),
        folder: id.into(),
        kind: ProviderKind::Azure,
        remote: DevopsRemote::Azure(AzureRemote {
            host: "dev.azure.com".into(),
            org: "example".into(),
            project: id.into(),
            repo: id.into(),
        }),
        group: id.into(),
    };
    let request = app.team_board.request;
    let send = |app: &mut App, message| drop(app::update(app, Msg::TeamBoard(message)));
    send(
        &mut app,
        TeamBoardMsg::Planned {
            request,
            result: Ok(BoardPlan {
                sources: vec![source("quick"), source("slow")],
                note: None,
            }),
        },
    );
    let items = |request, group: &str, result| TeamBoardMsg::Read {
        request,
        read: BoardRead::Items {
            group: group.into(),
            scope: BoardScope::Sprint,
            result,
        },
    };
    send(&mut app, items(request, "quick", Ok(vec![item()])));
    send(&mut app, items(request - 1, "slow", Ok(vec![item()])));

    let shown = view_model(&app.team_board, &[]).items;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, "quick");
    assert!(app.team_board.loading);

    send(&mut app, items(request, "slow", Err("Not reached.".into())));
    let data = app.team_board.data.as_ref().expect("board data");
    assert_eq!(data.projects[1].error.as_deref(), Some("Not reached."));
    assert_eq!(data.projects[0].items.len(), 1);
}

#[test]
fn the_kept_board_holds_rows_and_no_descriptions_or_errors() {
    let data = TeamBoardData {
        projects: vec![BoardProject {
            id: "one".into(),
            name: "One".into(),
            folder: "one".into(),
            provider: ProviderKind::Azure,
            prs: Vec::new(),
            items: vec![item()],
            deployments: Vec::new(),
            error: Some("token abc123".into()),
        }],
        error: None,
        note: None,
    };
    let kept = board_cache::encode(&data, BoardScope::Sprint);
    assert!(!kept.contains("abc123") && !kept.contains(&item().description));
    let back = board_cache::decode(&kept, BoardScope::Sprint).expect("kept board");
    assert_eq!(back.projects[0].items[0].title, item().title);
    let other = board_cache::decode(&kept, BoardScope::Open).expect("kept board");
    assert!(other.projects[0].items.is_empty());
    assert!(board_cache::decode("{broken", BoardScope::Sprint).is_none());
}

#[test]
fn a_read_that_panics_or_never_answers_ends_as_an_error() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let limit = Duration::from_millis(200);
    runtime.block_on(async {
        assert_eq!(within(limit, || 7).await, Ok(7));
        let lost: Result<u8, String> = within(limit, || panic!("a read that breaks")).await;
        assert!(lost.is_err());
        let slow = within(limit, || std::thread::sleep(Duration::from_secs(1))).await;
        assert!(slow.is_err());
    });
}
