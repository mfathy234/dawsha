//! Team Board requests: provider reads and work item lookups run away from the window thread.

use std::time::{Duration, Instant};

use iced::Task;

use super::{delivery, App, Layout, Msg};
use crate::delivery_load::{load_team_board, load_work_item};
use crate::delivery_ui::{DeliveryItem, DeliveryMsg, DeliveryPr};
use crate::team_board_ui::TeamBoardMsg as Bm;

/// Opens the Team Board and reads its first provider snapshot.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    refresh(app)
}

/// Handles one Team Board message or provider result.
pub(super) fn update(app: &mut App, message: Bm) -> Task<Msg> {
    match message {
        Bm::Refresh => refresh(app),
        Bm::ScopeChanged(scope) => {
            app.team_board.scope = scope;
            app.team_board.request = app.team_board.request.saturating_add(1);
            app.team_board.loading = false;
            app.team_board.data = None;
            app.team_board.detail = None;
            app.team_board.detail_request = None;
            refresh(app)
        }
        Bm::QueryChanged(query) => {
            app.team_board.query = query;
            Task::none()
        }
        Bm::TabChanged(tab) => {
            app.team_board.tab = tab;
            Task::none()
        }
        Bm::PrShowChanged(show) => {
            app.team_board.pr_show = show;
            Task::none()
        }
        Bm::PrAuthorChanged(author) => {
            app.team_board.pr_author = author;
            Task::none()
        }
        Bm::ProjectChanged(project) => {
            app.team_board.project_filter = project;
            Task::none()
        }
        Bm::ItemPersonChanged(person) => {
            app.team_board.item_person = person;
            Task::none()
        }
        Bm::ItemTypeChanged(kind) => {
            app.team_board.item_type = kind;
            Task::none()
        }
        Bm::Loaded {
            request,
            scope,
            result,
        } => {
            if request != app.team_board.request || scope != app.team_board.scope {
                return Task::none();
            }
            app.team_board.loading = false;
            app.team_board.read_at = Some(Instant::now());
            match result {
                Ok(data) => {
                    app.team_board.error = None;
                    app.team_board.data = Some(data);
                }
                Err(error) => {
                    app.team_board.error = Some(error);
                    app.team_board.data = None;
                }
            }
            Task::none()
        }
        Bm::Lookup { project_id, id } => lookup(app, project_id, id),
        Bm::DetailLoaded {
            request,
            project_id,
            id,
            result,
        } => {
            let current = app.team_board.detail_request.as_ref();
            if current != Some(&(request, project_id, id)) {
                return Task::none();
            }
            app.team_board.detail_request = None;
            match result {
                Ok(detail) => {
                    app.team_board.error = None;
                    app.team_board.detail = Some(*detail);
                }
                Err(error) => app.team_board.error = Some(error),
            }
            Task::none()
        }
        Bm::OpenPullRequest { project_id, id } => open_pull(app, &project_id, id),
        Bm::StartItem { project_id, id } => start_item(app, &project_id, id),
    }
}

/// Refreshes a visible Board after the connected accounts interval has elapsed.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let interval = Duration::from_secs(app.settings.devops_refresh_minutes.saturating_mul(60))
        .saturating_sub(Duration::from_secs(5));
    if app.layout == Layout::TeamBoard
        && app
            .team_board
            .read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= interval)
    {
        refresh(app)
    } else {
        Task::none()
    }
}

fn inputs(app: &App) -> (Option<std::path::PathBuf>, Vec<String>) {
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    (user_data, app.settings.recent_folders.clone())
}

fn refresh(app: &mut App) -> Task<Msg> {
    if app.team_board.loading {
        return Task::none();
    }
    app.team_board.request = app.team_board.request.saturating_add(1);
    app.team_board.loading = true;
    app.team_board.error = None;
    app.team_board.detail = None;
    app.team_board.detail_request = None;
    let request = app.team_board.request;
    let scope = app.team_board.scope;
    let (user_data, folders) = inputs(app);
    Task::perform(
        async move { load_team_board(user_data.as_deref(), &folders, scope) },
        move |result| {
            Msg::TeamBoard(Bm::Loaded {
                request,
                scope,
                result,
            })
        },
    )
}

fn lookup(app: &mut App, project_id: String, id: u64) -> Task<Msg> {
    let exists = app.team_board.data.as_ref().is_some_and(|data| {
        data.projects.iter().any(|project| {
            project.id == project_id && project.items.iter().any(|item| item.id == id)
        })
    });
    if !exists {
        app.team_board.error = Some("That work item is no longer on the Board.".to_string());
        return Task::none();
    }
    app.team_board.detail_counter = app.team_board.detail_counter.saturating_add(1);
    let request = app.team_board.detail_counter;
    app.team_board.detail_request = Some((request, project_id.clone(), id));
    app.team_board.detail = None;
    let (user_data, folders) = inputs(app);
    let lookup_project = project_id.clone();
    Task::perform(
        async move { load_work_item(user_data.as_deref(), &folders, &lookup_project, id).map(Box::new) },
        move |result| {
            Msg::TeamBoard(Bm::DetailLoaded {
                request,
                project_id,
                id,
                result,
            })
        },
    )
}

fn open_pull(app: &mut App, project_id: &str, id: u64) -> Task<Msg> {
    let Some(data) = app.team_board.data.as_ref() else {
        return Task::none();
    };
    let pulls: Vec<DeliveryPr> = data
        .projects
        .iter()
        .flat_map(|project| {
            project.prs.iter().cloned().map(|pr| DeliveryPr {
                folder: project.folder.clone(),
                project: project.name.clone(),
                provider: Some(project.provider),
                pr,
            })
        })
        .collect();
    let project_name = data
        .projects
        .iter()
        .find(|project| project.id == project_id)
        .map(|project| project.name.as_str());
    let Some(index) = pulls
        .iter()
        .position(|entry| Some(entry.project.as_str()) == project_name && entry.pr.id == id)
    else {
        app.team_board.error = Some("That pull request is no longer on the Board.".to_string());
        return Task::none();
    };
    app.delivery.prs = crate::delivery_ui::pr_rows(&pulls);
    app.layout = Layout::Delivery;
    delivery::delivery_update(app, DeliveryMsg::OpenDetail(index))
}

fn start_item(app: &mut App, project_id: &str, id: u64) -> Task<Msg> {
    let Some(data) = app.team_board.data.as_ref() else {
        return Task::none();
    };
    let items: Vec<DeliveryItem> = data
        .projects
        .iter()
        .flat_map(|project| {
            project.items.iter().cloned().map(|item| DeliveryItem {
                project: project.name.clone(),
                folder: project.folder.clone(),
                provider: Some(project.provider),
                item,
            })
        })
        .collect();
    let project_name = data
        .projects
        .iter()
        .find(|project| project.id == project_id)
        .map(|project| project.name.as_str());
    let Some(index) = items
        .iter()
        .position(|entry| Some(entry.project.as_str()) == project_name && entry.item.id == id)
    else {
        app.team_board.error = Some("That work item is no longer on the Board.".to_string());
        return Task::none();
    };
    app.delivery.items = crate::delivery_ui::item_rows(&items);
    app.delivery.item_sources = items;
    app.layout = Layout::Delivery;
    delivery::delivery_update(app, DeliveryMsg::StartItem(index))
}
