//! Reading the status line's files off the window's thread, and giving a pane its footer's room.

use super::panes::resize_all;
use super::{App, Layout, Msg};
use crate::codex_status::CodexCache;
use crate::layout::Rect;
use crate::live_info::{foot, Fit, Foot};
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_status::{CachedStatus, StatusInfo};
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const READ_EVERY: Duration = Duration::from_secs(2);
/// The same while no window of Dawsha shows.
const HIDDEN_EVERY: Duration = Duration::from_secs(15);

/// One read of the status folder.
#[derive(Debug, Clone)]
pub struct StatusRead {
    infos: Vec<StatusInfo>,
    cache: HashMap<PathBuf, CachedStatus>,
    codex_cache: CodexCache,
}

/// What the Git reading already held says changed in a pane's repository, when anything did.
pub fn pane_changes(app: &App, pane: &Pane) -> Option<(usize, u64, u64)> {
    use crate::app::PaneGitStatus;
    let launch = pane.launch.as_ref()?;
    let status = app
        .pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))?;
    let PaneGitStatus::Ready(repository) = status else {
        return None;
    };
    let files = &repository.info.files;
    (!files.is_empty()).then(|| {
        (
            files.len(),
            files.iter().filter_map(|file| file.added).sum(),
            files.iter().filter_map(|file| file.removed).sum(),
        )
    })
}

/// The footer of one pane, from what the window holds now.
pub fn pane_foot(app: &App, pane: &Pane) -> Option<Foot> {
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|session| app.live.statuses.get(session));
    let git = pane.launch.as_ref().and_then(|launch| {
        app.pane_git_roots
            .get(&launch.cwd)
            .and_then(|root| app.pane_git_status.get(root))
            .or_else(|| app.pane_git_status.get(&launch.cwd))
    });
    // The line above the terminal already counts the steps while there is one.
    let counted = super::quiet::plan(app, pane.snapshot.session).is_some();
    let plan = app
        .todo_feed
        .get(&pane.snapshot.session)
        .filter(|_| !counted)
        .map(|progress| (progress.done, progress.total));
    let now = u64::try_from(crate::services::now_millis()).unwrap_or(0);
    let mut shown = foot(pane, status, git, plan, now);
    if let (true, Some(shown)) = (pane.local, shown.as_mut()) {
        let model = app.chat.model_name_of(pane.snapshot.session);
        shown.model = model.or_else(|| shown.model.take());
    }
    let memory = app.live.memory.get(&pane.snapshot.session);
    if let Some(bytes) = memory {
        let megabytes = (bytes / (1024.0 * 1024.0)).round();
        shown.get_or_insert_with(Foot::default).memory = Some(format!("{megabytes:.0} MB"));
    }
    shown
}

/// The model shown for a pane, from chat state or the status line already read for it.
pub fn model_name(app: &App, pane: &Pane) -> Option<String> {
    app.chat
        .model_name_of(pane.snapshot.session)
        .or_else(|| {
            pane.agent_session
                .as_ref()
                .and_then(|session| app.live.statuses.get(session))
                .and_then(|status| status.model_name.clone())
                .filter(|model| !model.is_empty())
        })
        .or_else(|| {
            let session = pane.agent_session.as_deref()?;
            app.ops
                .snapshots
                .iter()
                .find(|snapshot| snapshot.session_id == session)?
                .model
                .clone()
                .filter(|model| !model.is_empty())
        })
}

/// The parts that fit a pane `width` wide. A maximized pane's header already names the branch.
pub fn fit(app: &App, width: f32) -> Fit {
    let mut fit = Fit::of(width);
    if app.layout == Layout::Focus && width >= 640.0 {
        fit.branch = false;
    }
    fit
}

/// Which of the panes now on screen have a footer; a hidden pane keeps what it had.
pub(super) fn footers(app: &App, visible: &[(usize, Rect)]) -> HashSet<SessionId> {
    let mut footers = app.live.footers.clone();
    // The board's peek has a reply box where a pane has its footer.
    let peek = app.layout == crate::app::Layout::Board;
    for (index, rect) in visible {
        let Some(pane) = app.panes.get(*index) else {
            continue;
        };
        let session = pane.snapshot.session;
        let ruled = app.rule_line(*index).is_some();
        if !peek && (ruled || pane_foot(app, pane).is_some_and(|foot| foot.shows(fit(app, rect.w))))
        {
            footers.insert(session);
        } else {
            footers.remove(&session);
        }
    }
    footers
}

/// Reads the status folder when it is due, and resizes the terminals when a footer comes or goes.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let memory = super::memory::tick(app, now);
    Task::batch([memory, status_tick(app, now)])
}

fn status_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let every = if crate::wake::seen(app) {
        READ_EVERY
    } else {
        HIDDEN_EVERY
    };
    if app
        .live
        .read_at
        .is_some_and(|at| now.duration_since(at) < every)
    {
        return Task::none();
    }
    app.live.read_at = Some(now);
    sync_footers(app);
    let claude = app
        .panes
        .iter()
        .any(|pane| pane.kind == crate::pane::Kind::Claude);
    let dir = app
        .agent_settings
        .user_data
        .as_ref()
        .filter(|_| claude)
        .map(|data| data.join("status"));
    let codex: Vec<String> = app
        .panes
        .iter()
        .filter(|pane| pane.kind == crate::pane::Kind::Codex)
        .filter_map(|pane| pane.agent_session.clone())
        .collect();
    let homes = app.locations.sessions.as_ref();
    let projects = homes.map(|homes| homes.claude_projects.clone());
    // Claude's status line says it all where it is set up; its log at least names the model.
    let unnamed: Vec<String> = app
        .panes
        .iter()
        .filter(|pane| pane.kind == crate::pane::Kind::Claude)
        .filter_map(|pane| pane.agent_session.clone())
        .collect();
    let home = homes
        .map(|homes| homes.codex.clone())
        .filter(|_| !codex.is_empty());
    if (dir.is_none() && home.is_none() && unnamed.is_empty()) || app.live.reading {
        return Task::none();
    }
    let mut cache = app.live.cache.clone();
    let mut codex_cache = app.live.codex_cache.clone();
    app.live.reading = true;
    crate::work::perform(
        async move {
            let mut infos = dir.map_or_else(Vec::new, |dir| {
                dawsha_status::read_status_dir(&dir, &mut cache, SystemTime::now())
            });
            if let Some(projects) = projects {
                let left: Vec<String> = unnamed
                    .into_iter()
                    .filter(|id| !infos.iter().any(|info| info.session_id == *id))
                    .collect();
                infos.extend(crate::claude_status::read(
                    &projects,
                    &left,
                    &mut codex_cache,
                ));
            }
            if let Some(home) = home {
                infos.extend(crate::codex_status::read(&home, &codex, &mut codex_cache));
            }
            StatusRead {
                infos,
                cache,
                codex_cache,
            }
        },
        Msg::LiveStatusRead,
    )
}

/// Keeps the newest reading of each session.
pub(super) fn read(app: &mut App, read: StatusRead) {
    app.live.reading = false;
    app.live.cache = read.cache;
    app.live.codex_cache = read.codex_cache;
    let mut statuses: HashMap<String, StatusInfo> = HashMap::new();
    for info in read.infos {
        let newer = statuses
            .get(&info.session_id)
            .is_none_or(|held| held.received_at <= info.received_at);
        if newer {
            statuses.insert(info.session_id.clone(), info);
        }
    }
    app.live.statuses = statuses;
    sync_footers(app);
}

/// Records which panes show a footer; their terminals get the rows that are left.
pub(super) fn sync_footers(app: &mut App) {
    let footers = footers(app, &app.visible());
    if footers != app.live.footers {
        resize_all(app);
    }
}
