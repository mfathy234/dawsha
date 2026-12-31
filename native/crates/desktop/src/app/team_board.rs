//! Team Board requests: provider reads and work item lookups run away from the window thread.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Task;

use super::prefs::change_settings;
use super::{delivery_review, App, Layout, Msg};
use crate::board_cache;
use crate::board_load::{self, BoardPlan, BoardRead, Source, AT_ONCE};
use crate::delivery_load::load_work_item;
use crate::delivery_ui::DeliveryItem;
use crate::team_board_saved::BoardFilters;
use crate::team_board_ui::{
    BoardProject, BoardTab, Pending, PrShow, RowKey, TeamBoardData, TeamBoardMsg as Bm,
    TeamBoardState,
};
use dawsha_devops::model::{BoardScope, ProviderKind, PullRequest};
use tokio::sync::Semaphore;

/// How long one read may take before its source is told it did not answer.
const LIMIT: Duration = Duration::from_secs(60);

/// How long what was read stands before coming back to the Board reads again.
const FRESH: Duration = Duration::from_secs(90);

/// The Board's reads wait here for their turn, in the order they were asked for.
static SLOTS: Semaphore = Semaphore::const_new(AT_ONCE);

/// Opens the Team Board: what was shown last stands at once, and it is read again unless it is still fresh.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    let failed = app.team_board.error.is_some()
        || app
            .team_board
            .data
            .iter()
            .any(|data| data.projects.iter().any(|project| project.error.is_some()));
    let fresh = !failed
        && app
            .team_board
            .read_at
            .is_some_and(|at| at.elapsed() < FRESH);
    if fresh || app.team_board.loading {
        return Task::none();
    }
    let cached = saved(app);
    Task::batch([cached, refresh(app, false)])
}

/// Reads what the Board showed last from this PC, when nothing is held yet. No request goes out.
pub(super) fn saved(app: &App) -> Task<Msg> {
    match cache_path(app) {
        Some(path) if app.team_board.data.is_none() => {
            let scope = app.team_board.scope;
            crate::work::perform(
                async move { board_cache::read(&path, scope).map(Box::new) },
                |data| Msg::TeamBoard(Bm::Cached(data)),
            )
        }
        _ => Task::none(),
    }
}

/// Where the last read is kept; nowhere for a window without a data folder.
fn cache_path(app: &App) -> Option<PathBuf> {
    app.locations
        .accounts
        .is_some()
        .then(board_cache::cache_path)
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
        Bm::Refresh => refresh(app, true),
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
        Bm::ScopeChanged(scope) => change_scope(app, scope),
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
        Bm::Cached(data) => {
            if let Some(data) = data {
                restore(&mut app.team_board, *data);
            }
            Task::none()
        }
        Bm::Planned { request, result } => {
            if request != app.team_board.request {
                return Task::none();
            }
            planned(app, result)
        }
        Bm::Read { request, read } => {
            if request != app.team_board.request {
                return Task::none();
            }
            arrived(app, read)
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
        refresh(app, false)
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

/// Looks at the folders again; each source is read when that is known. `force` also asks for a new sign-in.
fn refresh(app: &mut App, force: bool) -> Task<Msg> {
    if app.team_board.loading {
        return Task::none();
    }
    let state = &mut app.team_board;
    state.request = state.request.saturating_add(1);
    state.loading = true;
    state.planning = true;
    state.pending.clear();
    let request = state.request;
    let (user_data, folders) = inputs(app);
    let hidden = app.settings.devops_hidden_project_ids.clone();
    plan(user_data, folders, hidden, force, move |result| {
        Msg::TeamBoard(Bm::Planned { request, result })
    })
}

/// Finds what there is to read, off the window's thread and within the time limit.
pub(super) fn plan(
    user_data: Option<PathBuf>,
    folders: Vec<String>,
    hidden: Vec<String>,
    force: bool,
    into: impl FnOnce(Result<BoardPlan, String>) -> Msg + Send + 'static,
) -> Task<Msg> {
    crate::work::perform(
        async move {
            crate::work::within(LIMIT, move || {
                board_load::plan_board(user_data.as_deref(), &folders, &hidden, force)
            })
            .await
            .and_then(|plan| plan)
        },
        into,
    )
}

/// One read, run when a slot is free. One that panics or takes too long answers with `failed`.
pub(super) fn read(
    run: impl FnOnce() -> BoardRead + Send + 'static,
    failed: impl FnOnce(String) -> BoardRead + Send + 'static,
    into: impl FnOnce(BoardRead) -> Msg + Send + 'static,
) -> Task<Msg> {
    crate::work::perform(
        async move {
            let _slot = SLOTS.acquire().await;
            crate::work::within(LIMIT, run).await.unwrap_or_else(failed)
        },
        into,
    )
}

fn answer(request: u64) -> impl FnOnce(BoardRead) -> Msg + Send + 'static {
    move |read| Msg::TeamBoard(Bm::Read { request, read })
}

pub(super) fn read_pulls(
    user_data: PathBuf,
    source: Source,
    into: impl FnOnce(BoardRead) -> Msg + Send + 'static,
) -> Task<Msg> {
    let id = source.id.clone();
    let lost = id.clone();
    read(
        move || BoardRead::Pulls {
            result: board_load::load_pulls(&user_data, &source),
            id,
        },
        move |error| BoardRead::Pulls {
            id: lost,
            result: Err(error),
        },
        into,
    )
}

pub(super) fn read_details(
    user_data: PathBuf,
    source: Source,
    pull: PullRequest,
    into: impl FnOnce(BoardRead) -> Msg + Send + 'static,
) -> Task<Msg> {
    let id = source.id.clone();
    let (lost, kept) = (id.clone(), pull.clone());
    read(
        move || BoardRead::Detail {
            pull: Box::new(board_load::load_details(&user_data, &source, pull)),
            id,
        },
        move |_| BoardRead::Detail {
            id: lost,
            pull: Box::new(kept),
        },
        into,
    )
}

fn read_items(app: &mut App, source: Source, user_data: PathBuf) -> Task<Msg> {
    let state = &mut app.team_board;
    let pending = Pending::Items(source.group.clone());
    if !state.pending.contains(&pending) {
        state.pending.push(pending);
    }
    let scope = state.scope;
    let group = source.group.clone();
    let lost = group.clone();
    read(
        move || BoardRead::Items {
            result: board_load::load_items(&user_data, &source, scope),
            group,
            scope,
        },
        move |error| BoardRead::Items {
            group: lost,
            scope,
            result: Err(error),
        },
        answer(state.request),
    )
}

/// The first source of each group, which reads the stories for all of them.
pub(super) fn groups(sources: &[Source]) -> Vec<Source> {
    let mut first: Vec<Source> = Vec::new();
    for source in sources {
        if first.iter().all(|known| known.group != source.group) {
            first.push(source.clone());
        }
    }
    first
}

fn planned(app: &mut App, result: Result<BoardPlan, String>) -> Task<Msg> {
    app.team_board.planning = false;
    let (user_data, _) = inputs(app);
    // A plan is only made with a data folder.
    let user_data = user_data.unwrap_or_default();
    let plan = match result {
        Ok(plan) => plan,
        Err(error) => {
            app.team_board.error = Some(error);
            return finish(app);
        }
    };
    let state = &mut app.team_board;
    state.error = None;
    state.unplaced.clear();
    let old = state.data.take().unwrap_or_default().projects;
    let projects = projects_of(&plan.sources, old);
    if plan
        .sources
        .iter()
        .all(|source| source.id != state.project_filter)
    {
        state.project_filter.clear();
    }
    state.data = Some(TeamBoardData {
        projects,
        error: None,
        note: plan.note,
    });
    state.sources = plan.sources;
    let request = state.request;
    let mut tasks = Vec::new();
    for source in state.sources.clone() {
        state.pending.push(Pending::Pulls(source.id.clone()));
        tasks.push(read_pulls(user_data.clone(), source, answer(request)));
    }
    for source in groups(&app.team_board.sources) {
        tasks.push(read_items(app, source, user_data.clone()));
    }
    tasks.push(finish(app));
    Task::batch(tasks)
}

/// A row for every source, keeping what one of them showed before.
pub(super) fn projects_of(sources: &[Source], mut old: Vec<BoardProject>) -> Vec<BoardProject> {
    sources
        .iter()
        .map(|source| {
            let kept = old
                .iter()
                .position(|project| project.id == source.id)
                .map(|at| old.swap_remove(at));
            let (prs, items) = kept.map(|kept| (kept.prs, kept.items)).unwrap_or_default();
            BoardProject {
                id: source.id.clone(),
                name: source.name.clone(),
                folder: source.folder.clone(),
                provider: source.kind,
                prs,
                items,
                deployments: Vec::new(),
                error: None,
            }
        })
        .collect()
}

fn change_scope(app: &mut App, scope: BoardScope) -> Task<Msg> {
    let state = &mut app.team_board;
    if state.scope == scope {
        return Task::none();
    }
    state.scope = scope;
    state.detail = None;
    state.detail_request = None;
    state.expanded = None;
    for project in state.data.iter_mut().flat_map(|data| &mut data.projects) {
        project.items.clear();
    }
    // Pull requests do not depend on the scope; only the stories are read again.
    let (user_data, _) = inputs(app);
    let sources = groups(&app.team_board.sources);
    match user_data {
        _ if app.team_board.planning => Task::none(),
        Some(user_data) if !sources.is_empty() => {
            app.team_board.loading = true;
            Task::batch(
                sources
                    .into_iter()
                    .map(|source| read_items(app, source, user_data.clone()))
                    .collect::<Vec<_>>(),
            )
        }
        _ => refresh(app, false),
    }
}

/// Puts one answer on the Board. A read that fails leaves the old rows and its own short error.
fn arrived(app: &mut App, read_back: BoardRead) -> Task<Msg> {
    let mut details = Vec::new();
    let state = &mut app.team_board;
    let done = match read_back {
        BoardRead::Pulls { id, result } => {
            let listed = result.map(|pulls| {
                let Some(project) = project_mut(state, &id) else {
                    return Vec::new();
                };
                if project.provider == ProviderKind::Github {
                    project.prs = pulls;
                    return Vec::new();
                }
                let new: Vec<u64> = pulls
                    .iter()
                    .filter(|pull| !pull.waiting_on_me)
                    .filter(|pull| project.prs.iter().all(|old| old.id != pull.id))
                    .map(|pull| pull.id)
                    .collect();
                project.prs = keep_details(&project.prs, pulls);
                let listed = project.prs.clone();
                state
                    .unplaced
                    .extend(new.into_iter().map(|number| (id.clone(), number)));
                listed
            });
            match listed {
                Ok(pulls) => details.extend(pulls.into_iter().map(|pull| (id.clone(), pull))),
                Err(error) => {
                    if let Some(project) = project_mut(state, &id) {
                        append_error(&mut project.error, &error);
                    }
                }
            }
            Pending::Pulls(id)
        }
        BoardRead::Items {
            group,
            scope,
            result,
        } => {
            if scope != state.scope {
                return Task::none();
            }
            let members: Vec<String> = state
                .sources
                .iter()
                .filter(|source| source.group == group)
                .map(|source| source.id.clone())
                .collect();
            for (at, id) in members.iter().enumerate() {
                let Some(project) = project_mut(state, id) else {
                    continue;
                };
                match &result {
                    Ok(items) => project.items.clone_from(items),
                    Err(error) if at == 0 => append_error(&mut project.error, error),
                    Err(_) => {}
                }
            }
            Pending::Items(group)
        }
        BoardRead::Detail { id, pull } => {
            let number = pull.id;
            if let Some(old) = project_mut(state, &id)
                .and_then(|project| project.prs.iter_mut().find(|old| old.id == number))
            {
                *old = *pull;
            }
            state.unplaced.remove(&(id.clone(), number));
            Pending::Detail(id, number)
        }
    };
    state.pending.retain(|pending| *pending != done);
    let (user_data, _) = inputs(app);
    let mut tasks = Vec::new();
    if let Some(user_data) = user_data {
        let request = app.team_board.request;
        for (id, pull) in details {
            let Some(source) = app.team_board.sources.iter().find(|source| source.id == id) else {
                continue;
            };
            let (source, user_data) = (source.clone(), user_data.clone());
            app.team_board
                .pending
                .push(Pending::Detail(id.clone(), pull.id));
            tasks.push(read_details(user_data, source, pull, answer(request)));
        }
    }
    tasks.push(finish(app));
    Task::batch(tasks)
}

/// Once nothing is left to come: the refresh is over and what it showed is kept.
fn finish(app: &mut App) -> Task<Msg> {
    if app.team_board.planning || !app.team_board.pending.is_empty() {
        return Task::none();
    }
    app.team_board.loading = false;
    app.team_board.read_at = Some(Instant::now());
    super::orch_inbox::changed(app);
    let scope = app.team_board.scope;
    let content = app
        .team_board
        .data
        .as_ref()
        .map(|data| board_cache::encode(data, scope));
    match (cache_path(app), content) {
        (Some(path), Some(content)) => {
            crate::work::perform(async move { board_cache::write(&path, &content) }, |()| {
                Msg::TeamBoard(Bm::Cached(None))
            })
        }
        _ => Task::none(),
    }
}

/// Puts the kept rows where nothing has arrived yet.
fn restore(state: &mut TeamBoardState, cached: TeamBoardData) {
    match state.data.as_mut() {
        Some(data) => fill(&mut data.projects, &cached, &state.sources, &state.pending),
        None => state.data = Some(cached),
    }
}

/// Fills the rows still being read with what they showed last.
pub(super) fn fill(
    projects: &mut [BoardProject],
    cached: &TeamBoardData,
    sources: &[Source],
    pending: &[Pending],
) {
    for project in projects {
        let Some(kept) = cached.projects.iter().find(|kept| kept.id == project.id) else {
            continue;
        };
        if pending.contains(&Pending::Pulls(project.id.clone())) && project.prs.is_empty() {
            project.prs.clone_from(&kept.prs);
        }
        let group = sources.iter().find(|source| source.id == project.id);
        if group.is_some_and(|source| pending.contains(&Pending::Items(source.group.clone())))
            && project.items.is_empty()
        {
            project.items.clone_from(&kept.items);
        }
    }
}

/// A newly listed pull request keeps what its details last said until they are read again.
pub(super) fn keep_details(old: &[PullRequest], new: Vec<PullRequest>) -> Vec<PullRequest> {
    new.into_iter()
        .map(|pull| {
            let Some(before) = old.iter().find(|before| before.id == pull.id) else {
                return pull;
            };
            PullRequest {
                pipeline: before.pipeline,
                new_comments: before.new_comments,
                last_comment_by_me: before.last_comment_by_me,
                unread_since_mine: before.unread_since_mine,
                work_items: before.work_items.clone(),
                ..pull
            }
        })
        .collect()
}

fn project_mut<'a>(state: &'a mut TeamBoardState, id: &str) -> Option<&'a mut BoardProject> {
    state
        .data
        .as_mut()?
        .projects
        .iter_mut()
        .find(|project| project.id == id)
}

pub(super) fn append_error(note: &mut Option<String>, next: &str) {
    match note {
        Some(current) => {
            current.push(' ');
            current.push_str(next);
        }
        None => *note = Some(next.to_string()),
    }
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
        async move {
            crate::work::within(LIMIT, move || {
                load_work_item(user_data.as_deref(), &folders, &lookup_project, id).map(Box::new)
            })
            .await
            .and_then(|detail| detail)
        },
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
