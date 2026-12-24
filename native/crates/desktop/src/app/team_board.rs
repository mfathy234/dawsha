//! Team Board requests: provider reads and work item lookups run away from the window thread.

use std::time::{Duration, Instant};

use iced::Task;

use super::prefs::change_settings;
use super::{delivery_review, App, Layout, Msg};
use crate::delivery_load::{load_team_board, load_work_item};
use crate::delivery_ui::DeliveryItem;
use crate::team_board_saved::BoardFilters;
use crate::team_board_ui::{
    BoardTab, PrShow, RowKey, TeamBoardData, TeamBoardMsg as Bm, TeamBoardState,
};

/// Opens the Team Board and reads its first provider snapshot.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    refresh(app)
}

/// Handles one Team Board message or provider result, and saves the tab and filters when they changed.
pub(super) fn update(app: &mut App, message: Bm) -> Task<Msg> {
    let before = BoardFilters::of(&app.team_board);
    let task = handle(app, message);
    let after = BoardFilters::of(&app.team_board);
    if after != before {
        change_settings(app, |settings| settings.board_filters = after);
    }
    task
}

fn handle(app: &mut App, message: Bm) -> Task<Msg> {
    match message {
        Bm::Refresh => refresh(app),
        Bm::ToggleSection(section) => {
            if !app.team_board.collapsed.remove(section) {
                app.team_board.collapsed.insert(section);
            }
            Task::none()
        }
        Bm::ClearFilters => {
            clear_filters(&mut app.team_board);
            Task::none()
        }
        Bm::ClearPills => {
            clear_pills(&mut app.team_board);
            Task::none()
        }
        Bm::PrBuildChanged(build) => {
            app.team_board.pr_build = build;
            app.team_board.open_pill = None;
            Task::none()
        }
        Bm::TogglePill(pill) => {
            let open = &mut app.team_board.open_pill;
            *open = (*open != Some(pill)).then_some(pill);
            app.team_board.menu_at = None;
            Task::none()
        }
        Bm::ClosePill => {
            app.team_board.open_pill = None;
            Task::none()
        }
        Bm::HoverRow(row) => {
            app.team_board.hovered = Some(row);
            Task::none()
        }
        Bm::LeaveRow(row) => {
            if app.team_board.hovered.as_ref() == Some(&row) {
                app.team_board.hovered = None;
            }
            Task::none()
        }
        Bm::OpenUrl(url) => {
            if let Err(error) = crate::external::open_web_url(&url) {
                app.status = error;
            }
            Task::none()
        }
        Bm::ScopeChanged(scope) => {
            app.team_board.scope = scope;
            app.team_board.request = app.team_board.request.saturating_add(1);
            app.team_board.loading = false;
            app.team_board.detail = None;
            app.team_board.detail_request = None;
            app.team_board.expanded = None;
            refresh(app)
        }
        Bm::QueryChanged(query) => {
            app.team_board.query = query;
            Task::none()
        }
        Bm::TabChanged(tab) => {
            app.team_board.tab = tab;
            app.team_board.selected = None;
            app.team_board.start_focus = false;
            app.team_board.open_pill = None;
            app.team_board.expanded = None;
            app.team_board.query.clear();
            Task::none()
        }
        Bm::PrShowChanged(show) => {
            app.team_board.pr_show = show;
            Task::none()
        }
        Bm::PrAuthorChanged(author) => {
            app.team_board.pr_author = author;
            app.team_board.open_pill = None;
            Task::none()
        }
        Bm::ProjectChanged(project) => {
            app.team_board.project_filter = project;
            app.team_board.open_pill = None;
            Task::none()
        }
        Bm::ItemPersonChanged(person) => {
            app.team_board.item_person = person;
            app.team_board.open_pill = None;
            Task::none()
        }
        Bm::ItemTypeChanged(kind) => {
            app.team_board.item_type = kind;
            app.team_board.open_pill = None;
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
                    let data = keep_read(app.team_board.data.take(), data);
                    let gone = !data
                        .projects
                        .iter()
                        .any(|project| project.id == app.team_board.project_filter);
                    if gone {
                        app.team_board.project_filter.clear();
                    }
                    app.team_board.data = Some(data);
                }
                Err(error) => app.team_board.error = Some(error),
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
        Bm::OpenPullRequest { project_id, id } => {
            app.team_board.selected = Some(RowKey::pull(&project_id, id));
            open_pull(app, &project_id, id)
        }
        Bm::StartItem { project_id, id } => start_item(app, &project_id, id),
    }
}

fn clear_filters(state: &mut TeamBoardState) {
    state.query.clear();
    state.project_filter.clear();
    state.open_pill = None;
    if state.tab == BoardTab::Items {
        state.item_person = "everyone".to_string();
        state.item_type.clear();
    } else {
        state.pr_show = PrShow::Everything;
        state.pr_author.clear();
        state.pr_build.clear();
    }
}

/// "Clear all": the pills go back to rest, the search and the switch stay.
fn clear_pills(state: &mut TeamBoardState) {
    state.project_filter.clear();
    state.open_pill = None;
    if state.tab == BoardTab::Items {
        state.item_person = "me".to_string();
        state.item_type.clear();
    } else {
        state.pr_author.clear();
        state.pr_build.clear();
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
    let request = app.team_board.request;
    let scope = app.team_board.scope;
    let (user_data, folders) = inputs(app);
    crate::work::perform(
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
    app.team_board.selected = Some(RowKey::item(&project_id, id));
    app.team_board.start_focus = false;
    let opened = Some((project_id.clone(), id));
    if app.team_board.expanded == opened {
        app.team_board.expanded = None;
        app.team_board.detail = None;
        app.team_board.detail_request = None;
        return Task::none();
    }
    app.team_board.expanded = opened;
    app.team_board.detail_counter = app.team_board.detail_counter.saturating_add(1);
    let request = app.team_board.detail_counter;
    app.team_board.detail_request = Some((request, project_id.clone(), id));
    app.team_board.detail = None;
    let (user_data, folders) = inputs(app);
    let lookup_project = project_id.clone();
    crate::work::perform(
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

/// Keeps what is on screen for a project whose new read failed: the error shows next to the old rows.
fn keep_read(old: Option<TeamBoardData>, mut new: TeamBoardData) -> TeamBoardData {
    let Some(old) = old else {
        return new;
    };
    for project in new
        .projects
        .iter_mut()
        .filter(|project| project.error.is_some())
    {
        let Some(before) = old.projects.iter().find(|item| item.id == project.id) else {
            continue;
        };
        if project.prs.is_empty() {
            project.prs.clone_from(&before.prs);
        }
        if project.items.is_empty() {
            project.items.clone_from(&before.items);
        }
        if project.deployments.is_empty() {
            project.deployments.clone_from(&before.deployments);
        }
    }
    new
}

/// Opens one pull request's review from the Board, by project id, leaving the Pull requests page's lists alone.
fn open_pull(app: &mut App, project_id: &str, id: u64) -> Task<Msg> {
    let found = app.team_board.data.as_ref().and_then(|data| {
        let project = data.projects.iter().find(|item| item.id == project_id)?;
        project
            .prs
            .iter()
            .find(|pull| pull.id == id)
            .map(|pull| (project.folder.clone(), project.provider, pull.url.clone()))
    });
    let Some((folder, provider, url)) = found else {
        app.team_board.error = Some("That pull request is no longer on the Board.".to_string());
        return Task::none();
    };
    app.layout = Layout::Delivery;
    app.work.mode = crate::work_ui::WorkMode::Pulls;
    let task = delivery_review::open(app, &folder, id, Some(provider), true);
    delivery_review::update_detail(app, |pane| pane.url = url);
    task
}

/// Offers the agents for one Board work item, found by project id. The Board stays on screen.
fn start_item(app: &mut App, project_id: &str, id: u64) -> Task<Msg> {
    let source = app.team_board.data.as_ref().and_then(|data| {
        let project = data.projects.iter().find(|item| item.id == project_id)?;
        let item = project.items.iter().find(|item| item.id == id)?;
        Some(DeliveryItem {
            project: project.name.clone(),
            folder: project.folder.clone(),
            provider: Some(project.provider),
            item: item.clone(),
        })
    });
    let Some(source) = source else {
        app.team_board.error = Some("That work item is no longer on the Board.".to_string());
        return Task::none();
    };
    super::item_start::offer(app, source)
}
