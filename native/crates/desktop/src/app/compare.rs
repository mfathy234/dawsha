//! "Ask two agents": the dialog, the two sessions it starts, and keeping or diffing their work.

use super::merge_back::running_in;
use super::sidebar::projects;
use super::worktree_flow::{launch_in_worktree, PendingPrompt};
use super::{App, Msg, LAUNCHERS};
use crate::layout::Rect;
use crate::pane::Kind;
use crate::settings::SavedCompare;
use crate::theme::GAP;
use crate::ui::tokens::SP3;
use crate::view::{COMPARE_FOOT as FOOT, COMPARE_HEAD as HEAD};
use crate::worktree_setup::{pending_path, store_at};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_core::message::Message;
use dawsha_workspace::{
    compare_sides, compare_status, create_compare_worktrees, probe_repo, remove_worktree,
    CompareSide, RepoProbe, SideStatus, WorktreeRemoval,
};
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;
use std::time::{Instant, SystemTime};

pub const PROMPT_MAX: usize = 8000;

/// The open "Ask two agents" dialog.
pub struct CompareDialog {
    pub project: String,
    pub agents: [Kind; 2],
    pub prompt: text_editor::Content,
    pub worktrees: bool,
    pub short: String,
    pub probe: Option<RepoProbe>,
    pub busy: bool,
    pub error: Option<String>,
}

/// Two sessions asked the same thing.
#[derive(Debug, Clone)]
pub struct Pair {
    pub short: String,
    pub prompt: String,
    pub project: String,
    pub repo: String,
    /// None when both agents share the project folder.
    pub sides: Option<[CompareSide; 2]>,
    pub agents: Option<[Kind; 2]>,
    pub sessions: [Option<SessionId>; 2],
    /// Sessions that were running before this pair was asked.
    pub skip: Vec<SessionId>,
}

/// A confirmation of the pair's actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareAsk {
    /// Close one side and keep the other.
    Close {
        short: String,
        keep: usize,
        title: String,
        body: String,
    },
    /// Remove the closed side's worktree and branch.
    Remove {
        repo: String,
        side: CompareSide,
        slot: usize,
        status: SideStatus,
    },
}

#[derive(Default)]
pub struct CompareState {
    pub dialog: Option<CompareDialog>,
    pub pairs: Vec<Pair>,
    pub ask: Option<CompareAsk>,
}

#[derive(Debug, Clone)]
pub enum CompareMsg {
    Open,
    Project(String),
    Agent(usize, Kind),
    Prompt(text_editor::Action),
    Worktrees(bool),
    Probed(String, RepoProbe),
    Start,
    Made(Result<[CompareSide; 2], String>),
    Keep(String, usize),
    KeepBoth(String),
    Diff(String),
    DiffRead(String, [SideStatus; 2]),
    CloseConfirm,
    Offered(String, CompareSide, usize, SideStatus),
    RemoveConfirm,
    Removed(String, Result<(), String>),
    CancelAsk,
    Cancel,
}

fn wrap(message: CompareMsg) -> Msg {
    Msg::Compare(message)
}

pub fn slot_label(slot: usize) -> &'static str {
    ["A", "B"][slot.min(1)]
}

fn short_id() -> String {
    crate::worktree_launch::short_id(SystemTime::now())
}

fn folder_of(app: &App, project: &str) -> Option<String> {
    projects(app)
        .into_iter()
        .find(|p| p.id == project)
        .map(|p| p.folder)
        .filter(|folder| !folder.is_empty() && is_local(Path::new(folder)))
}

fn probe(app: &mut App) -> Task<Msg> {
    let Some(project) = app.compare.dialog.as_ref().map(|d| d.project.clone()) else {
        return Task::none();
    };
    let Some(folder) = folder_of(app, &project) else {
        if let Some(dialog) = app.compare.dialog.as_mut() {
            dialog.probe = Some(RepoProbe::default());
            dialog.worktrees = false;
        }
        return Task::none();
    };
    crate::work::perform(async move { probe_repo(&folder) }, move |found| {
        wrap(CompareMsg::Probed(project.clone(), found))
    })
}

fn open(app: &mut App) -> Task<Msg> {
    app.show_new = false;
    let listed = projects(app);
    let Some(first) = listed.first() else {
        app.status = "Add a project first, then ask two agents.".into();
        return Task::none();
    };
    let focused = super::sidebar::sessions(app)
        .into_iter()
        .find(|session| session.pane == app.focused)
        .map(|session| session.project)
        .filter(|id| listed.iter().any(|p| &p.id == id));
    app.compare.dialog = Some(CompareDialog {
        project: focused.unwrap_or_else(|| first.id.clone()),
        agents: [Kind::Claude, Kind::Codex],
        prompt: text_editor::Content::new(),
        worktrees: true,
        short: short_id(),
        probe: None,
        busy: false,
        error: None,
    });
    probe(app)
}

fn start(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.compare.dialog.as_ref() else {
        return Task::none();
    };
    if dialog.busy || dialog.probe.is_none() {
        return Task::none();
    }
    let text = dialog.prompt.text().trim().to_string();
    let project = dialog.project.clone();
    let (worktrees, short) = (dialog.worktrees, dialog.short.clone());
    let folder = folder_of(app, &project);
    let refused = if text.is_empty() {
        Some("Enter the prompt to send to both agents.".to_string())
    } else if text.chars().count() > PROMPT_MAX {
        Some(format!(
            "The prompt is longer than {PROMPT_MAX} characters."
        ))
    } else if folder.is_none() {
        Some("The project folder is not usable.".to_string())
    } else if app.link.is_none() {
        Some("Not connected to the session supervisor.".to_string())
    } else {
        None
    };
    if let Some(dialog) = app.compare.dialog.as_mut() {
        dialog.error.clone_from(&refused);
        dialog.busy = refused.is_none() && worktrees;
    }
    let Some(folder) = folder.filter(|_| refused.is_none()) else {
        return Task::none();
    };
    if !worktrees {
        begin(app, None);
        return Task::none();
    }
    crate::work::perform(
        async move {
            let mut store = store_at(pending_path());
            create_compare_worktrees(&mut store, &folder, &short, Instant::now())
        },
        |made| wrap(CompareMsg::Made(made)),
    )
}

/// Starts both sessions of the dialog, in their worktrees or in the project folder.
fn begin(app: &mut App, sides: Option<[CompareSide; 2]>) {
    let Some(dialog) = app.compare.dialog.take() else {
        return;
    };
    let Some(project) = projects(app).into_iter().find(|p| p.id == dialog.project) else {
        return;
    };
    let prompt = dialog.prompt.text().trim().to_string();
    let skip: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    for (slot, agent) in dialog.agents.into_iter().enumerate() {
        let Some(index) = LAUNCHERS.iter().position(|(kind, _, _)| *kind == agent) else {
            continue;
        };
        match &sides {
            Some(sides) => launch_in_worktree(
                app,
                index,
                &project.folder,
                sides[slot].path.clone(),
                Some(prompt.clone()),
            ),
            None => {
                super::launch::spawn_launcher(app, index, Vec::new(), project.folder.clone());
                app.pending_prompts.push(PendingPrompt {
                    cwd: project.folder.clone(),
                    text: prompt.clone(),
                    queued: Instant::now(),
                    seen: None,
                    submit: true,
                    skip: skip.clone(),
                    shell: false,
                });
            }
        }
    }
    if sides.is_some() {
        let saved = SavedCompare {
            short: dialog.short.clone(),
            repo: project.folder.clone(),
            project: project.name.clone(),
            prompt: prompt.clone(),
            panes: None,
        };
        super::change_settings(app, |s| {
            s.compares.retain(|c| c.short != saved.short);
            s.compares.push(saved);
        });
    }
    app.compare.pairs.push(Pair {
        short: dialog.short,
        prompt,
        project: project.name,
        repo: project.folder,
        sides,
        agents: Some(dialog.agents),
        sessions: [None, None],
        skip,
    });
    app.layout = super::Layout::Grid;
}

/// Finds the panes of each pair as they appear, and brings back the pairs saved by an earlier window.
pub(super) fn tick(app: &mut App) {
    let saved: Vec<SavedCompare> = app
        .settings
        .compares
        .iter()
        .filter(|saved| !app.compare.pairs.iter().any(|p| p.short == saved.short))
        .cloned()
        .collect();
    let mut changed = false;
    for saved in saved {
        if let Some(panes) = saved.panes {
            changed |= restore_shared(app, saved, panes);
            continue;
        }
        let sides = compare_sides(&saved.repo, &saved.short);
        let present = app.panes.iter().any(|pane| {
            sides
                .iter()
                .any(|side| super::worktree_flow::pane_in_folder(pane, &side.path))
        });
        if present {
            app.compare.pairs.push(Pair {
                short: saved.short,
                prompt: saved.prompt,
                project: saved.project,
                repo: saved.repo,
                sides: Some(sides),
                agents: None,
                sessions: [None, None],
                skip: Vec::new(),
            });
        }
    }
    let mut taken: Vec<SessionId> = app
        .compare
        .pairs
        .iter()
        .flat_map(|pair| pair.sessions.into_iter().flatten())
        .collect();
    let mut matched: Vec<String> = Vec::new();
    for pair in &mut app.compare.pairs {
        for slot in 0..2 {
            let alive = pair.sessions[slot]
                .is_some_and(|id| app.panes.iter().any(|pane| pane.snapshot.session == id));
            if alive {
                continue;
            }
            let folder = pair
                .sides
                .as_ref()
                .map_or(pair.repo.as_str(), |sides| sides[slot].path.as_str());
            let found = app.panes.iter().find(|pane| {
                let id = pane.snapshot.session;
                pane.kind.agent().is_some()
                    && pair.agents.is_none_or(|agents| agents[slot] == pane.kind)
                    && !taken.contains(&id)
                    && !pair.skip.contains(&id)
                    && super::worktree_flow::pane_in_folder(pane, folder)
            });
            if let Some(pane) = found {
                pair.sessions[slot] = Some(pane.snapshot.session);
                taken.push(pane.snapshot.session);
                changed = true;
                if pair.sides.is_none() {
                    matched.push(pair.short.clone());
                }
            }
        }
    }
    save_shared(app, &matched);
    if changed {
        super::panes::resize_all(app);
    }
}

/// Remembers which two sessions a pair sharing its folder is made of.
fn save_shared(app: &mut App, shorts: &[String]) {
    let side = |session: Option<SessionId>| {
        let pane = app.panes.get(pane_of(app, session)?)?;
        Some((session?.0, pane.launch.as_ref()?.started_at))
    };
    let found: Vec<SavedCompare> = app
        .compare
        .pairs
        .iter()
        .filter(|pair| shorts.contains(&pair.short))
        .filter_map(|pair| {
            Some(SavedCompare {
                short: pair.short.clone(),
                repo: pair.repo.clone(),
                project: pair.project.clone(),
                prompt: pair.prompt.clone(),
                panes: Some([side(pair.sessions[0])?, side(pair.sessions[1])?]),
            })
        })
        .filter(|saved| !app.settings.compares.contains(saved))
        .collect();
    for saved in found {
        super::change_settings(app, |s| {
            s.compares.retain(|c| c.short != saved.short);
            s.compares.push(saved);
        });
    }
}

/// Brings back a shared pair once both of its sessions are on screen again.
fn restore_shared(app: &mut App, saved: SavedCompare, panes: [(u64, u64); 2]) -> bool {
    let find = |(session, started): (u64, u64)| {
        app.panes.iter().find(|pane| {
            pane.snapshot.session.0 == session
                && pane
                    .launch
                    .as_ref()
                    .is_some_and(|launch| launch.started_at == started)
        })
    };
    let (Some(a), Some(b)) = (find(panes[0]), find(panes[1])) else {
        return false;
    };
    let sessions = [a.snapshot.session, b.snapshot.session];
    let agents = [a.kind, b.kind];
    let skip = app
        .panes
        .iter()
        .map(|pane| pane.snapshot.session)
        .filter(|session| !sessions.contains(session))
        .collect();
    app.compare.pairs.push(Pair {
        short: saved.short,
        prompt: saved.prompt,
        project: saved.project,
        repo: saved.repo,
        sides: None,
        agents: Some(agents),
        sessions: sessions.map(Some),
        skip,
    });
    true
}

/// A pair whose two panes touch: the positions in `shown` of side A and side B, and whether
/// one sits above the other.
fn beside(app: &App, pair: &Pair, shown: &[(usize, Rect)]) -> Option<([usize; 2], bool)> {
    let at = |slot: usize| {
        let session = pair.sessions[slot]?;
        shown
            .iter()
            .position(|(i, _)| app.panes[*i].snapshot.session == session)
    };
    let (a, b) = (at(0)?, at(1)?);
    let (one, two) = (shown[a].1, shown[b].1);
    // Nothing but the gap between them: another pane in between would be covered.
    let reach = GAP + 2.0 * SP3 + 1.0;
    let (left, right) = if one.x < two.x {
        (one, two)
    } else {
        (two, one)
    };
    if left.y == right.y && left.h == right.h && right.x - left.x - left.w <= reach {
        return Some(([a, b], false));
    }
    let (top, bottom) = if one.y < two.y {
        (one, two)
    } else {
        (two, one)
    };
    (top.x == bottom.x && top.w == bottom.w && bottom.y - top.y - top.h <= reach)
        .then_some(([a, b], true))
}

/// Makes room around touching pairs for their header and footer, side A first.
pub(super) fn arrange(app: &App, shown: &mut [(usize, Rect)]) {
    for pair in &app.compare.pairs {
        let Some(([a, b], stacked)) = beside(app, pair, shown) else {
            continue;
        };
        let (one, two) = (shown[a].1, shown[b].1);
        if (stacked && one.y > two.y) || (!stacked && one.x > two.x) {
            shown[a].1 = two;
            shown[b].1 = one;
        }
        if stacked {
            shown[a].1.y += HEAD + SP3;
            shown[a].1.h = (shown[a].1.h - HEAD - SP3).max(1.0);
            shown[b].1.h = (shown[b].1.h - FOOT - SP3).max(1.0);
            for at in [a, b] {
                shown[at].1.x += SP3;
                shown[at].1.w -= 2.0 * SP3;
            }
        } else {
            for at in [a, b] {
                let rect = &mut shown[at].1;
                rect.y += HEAD + SP3;
                rect.h = (rect.h - HEAD - FOOT - 2.0 * SP3).max(1.0);
            }
            shown[a].1.x += SP3;
            shown[a].1.w -= SP3;
            shown[b].1.w -= SP3;
        }
    }
}

/// The pairs drawn as a group, each with the rectangle of its ground.
pub fn groups(app: &App) -> Vec<(&Pair, Rect)> {
    if app.layout != super::Layout::Grid {
        return Vec::new();
    }
    let shown = app.visible();
    app.compare
        .pairs
        .iter()
        .filter_map(|pair| {
            let ([a, b], _) = beside(app, pair, &shown)?;
            let (a, b) = (shown[a].1, shown[b].1);
            let area = Rect {
                x: a.x - SP3,
                y: a.y - HEAD - SP3,
                w: b.x + b.w - a.x + 2.0 * SP3,
                h: b.y + b.h - a.y + HEAD + FOOT + 2.0 * SP3,
            };
            Some((pair, area))
        })
        .collect()
}

/// The pair a session belongs to, and its side.
pub fn side_of(app: &App, session: SessionId) -> Option<(&Pair, usize)> {
    app.compare.pairs.iter().find_map(|pair| {
        (0..2)
            .find(|slot| pair.sessions[*slot] == Some(session))
            .map(|slot| (pair, slot))
    })
}

/// Forgets the pair; the panes and worktrees stay.
fn unlink(app: &mut App, short: &str) {
    app.compare.pairs.retain(|pair| pair.short != short);
    if app.settings.compares.iter().any(|c| c.short == short) {
        super::change_settings(app, |s| s.compares.retain(|c| c.short != short));
    }
    super::panes::resize_all(app);
}

/// A worktree was removed elsewhere: a pair that had it is over.
pub(super) fn forget_side(app: &mut App, path: &str) {
    let short = app
        .compare
        .pairs
        .iter()
        .find(|pair| {
            pair.sides
                .as_ref()
                .is_some_and(|sides| sides.iter().any(|side| side.path == path))
        })
        .map(|pair| pair.short.clone());
    if let Some(short) = short {
        unlink(app, &short);
    }
}

pub(super) fn pair<'a>(app: &'a App, short: &str) -> Option<&'a Pair> {
    app.compare.pairs.iter().find(|pair| pair.short == short)
}

fn pane_of(app: &App, session: Option<SessionId>) -> Option<usize> {
    let session = session?;
    app.panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
}

fn keep(app: &mut App, short: String, keep: usize) {
    let other = 1 - keep.min(1);
    let Some(pair) = pair(app, &short) else {
        return;
    };
    let Some(index) = pane_of(app, pair.sessions[other]) else {
        app.status = "That session is not open any more.".into();
        return;
    };
    let pane = &app.panes[index];
    let title = pane.name.to_uppercase();
    let body = format!(
        "Keeping {} stops the {} session {title} in {}. Its files stay on disk.",
        slot_label(keep),
        pane.kind.label(),
        pair.project
    );
    app.sidebar.menu = None;
    app.compare.ask = Some(CompareAsk::Close {
        short,
        keep,
        title: format!("Close {}: {title}", slot_label(other)),
        body,
    });
}

fn close_confirmed(app: &mut App) -> Task<Msg> {
    let Some(CompareAsk::Close { short, keep, .. }) = app.compare.ask.take() else {
        return Task::none();
    };
    let other = 1 - keep.min(1);
    let Some(pair) = pair(app, &short).cloned() else {
        return Task::none();
    };
    if let Some(index) = pane_of(app, pair.sessions[other]) {
        let session = app.panes[index].snapshot.session;
        app.send(Message::Kill { session });
        super::panes::remove_pane(app, index);
    }
    unlink(app, &short);
    let Some(sides) = pair.sides else {
        return Task::none();
    };
    let (repo, side) = (pair.repo, sides[other].clone());
    crate::work::perform(
        async move {
            let status = compare_status(&repo, &side);
            (repo, side, status)
        },
        move |(repo, side, status)| wrap(CompareMsg::Offered(repo, side, other, status)),
    )
}

fn remove_confirmed(app: &mut App) -> Task<Msg> {
    let Some(CompareAsk::Remove {
        repo, side, status, ..
    }) = app.compare.ask.take()
    else {
        return Task::none();
    };
    if running_in(app, &side.path) {
        app.status =
            "Its session is still running. Close the session first, then remove the worktree."
                .into();
        return Task::none();
    }
    crate::work::perform(
        async move {
            let now = compare_status(&repo, &side);
            let grew = now.dirty_files > status.dirty_files || now.commits > status.commits;
            let result = if grew {
                Err("The worktree gained work since you confirmed, so it was kept.".to_string())
            } else {
                remove_worktree(&WorktreeRemoval {
                    repo,
                    path: side.path,
                    branch: side.branch.clone(),
                    force: status.dirty_files > 0 || status.commits > 0,
                })
            };
            (side.branch, result)
        },
        |(branch, result)| wrap(CompareMsg::Removed(branch, result)),
    )
}

fn diff(app: &mut App, short: String) -> Task<Msg> {
    app.sidebar.menu = None;
    let Some(pair) = pair(app, &short) else {
        return Task::none();
    };
    let Some(sides) = pair.sides.clone() else {
        app.status = "This pair shares one folder, so there is nothing to diff.".into();
        return Task::none();
    };
    let repo = pair.repo.clone();
    crate::work::perform(
        async move { sides.map(|side| compare_status(&repo, &side)) },
        move |status| wrap(CompareMsg::DiffRead(short.clone(), status)),
    )
}

/// Runs git itself in a pane, with no shell in between.
fn diff_read(app: &mut App, short: &str, status: [SideStatus; 2]) {
    let Some(sides) = pair(app, short).and_then(|pair| pair.sides.clone()) else {
        return;
    };
    if status.iter().any(|side| !side.exists) {
        app.status = "One of the worktrees is gone, so the two sides cannot be compared.".into();
        return;
    }
    let [a, b] = sides;
    let dirty = status.iter().any(|side| side.dirty_files > 0);
    let mut args = vec!["--no-pager".to_string(), "diff".to_string()];
    if dirty {
        args.extend([
            "--no-index".to_string(),
            "--".to_string(),
            a.path.clone(),
            b.path,
        ]);
    } else {
        args.extend([a.branch, b.branch]);
    }
    let (cols, rows) = super::panes::next_size(app);
    app.send(Message::Spawn {
        program: "git".to_string(),
        args,
        cols,
        rows,
        cwd: a.path,
    });
}

pub(super) fn update(app: &mut App, message: CompareMsg) -> Task<Msg> {
    match message {
        CompareMsg::Open => return open(app),
        CompareMsg::Project(id) => {
            if let Some(dialog) = app.compare.dialog.as_mut() {
                dialog.project = id;
                dialog.probe = None;
                dialog.worktrees = true;
                dialog.error = None;
            }
            return probe(app);
        }
        CompareMsg::Agent(slot, kind) => {
            if let Some(dialog) = app.compare.dialog.as_mut() {
                dialog.agents[slot.min(1)] = kind;
            }
        }
        CompareMsg::Prompt(action) => {
            if let Some(dialog) = app.compare.dialog.as_mut() {
                if action.is_edit() {
                    dialog.error = None;
                }
                dialog.prompt.perform(action);
            }
        }
        CompareMsg::Worktrees(on) => {
            if let Some(dialog) = app.compare.dialog.as_mut() {
                dialog.worktrees = on;
            }
        }
        CompareMsg::Probed(project, found) => {
            if let Some(dialog) = app.compare.dialog.as_mut() {
                if dialog.project == project {
                    dialog.worktrees = found.is_repo && found.has_commits;
                    dialog.probe = Some(found);
                }
            }
        }
        CompareMsg::Start => return start(app),
        CompareMsg::Made(made) => match made {
            Ok(sides) if app.compare.dialog.is_some() => begin(app, Some(sides)),
            Ok(sides) => {
                app.status = format!(
                    "The worktrees {} and {} were made, but no session was started.",
                    sides[0].path, sides[1].path
                );
            }
            Err(error) => {
                if let Some(dialog) = app.compare.dialog.as_mut() {
                    dialog.busy = false;
                    dialog.short = short_id();
                    dialog.error = Some(error);
                }
            }
        },
        CompareMsg::Keep(short, slot) => keep(app, short, slot),
        CompareMsg::KeepBoth(short) => {
            app.sidebar.menu = None;
            let shared = pair(app, &short).is_some_and(|pair| pair.sides.is_none());
            unlink(app, &short);
            if !shared {
                app.status =
                    "Kept both panes. Their worktrees stay until you remove them yourself.".into();
            }
        }
        CompareMsg::Diff(short) => return diff(app, short),
        CompareMsg::DiffRead(short, status) => diff_read(app, &short, status),
        CompareMsg::CloseConfirm => return close_confirmed(app),
        CompareMsg::Offered(repo, side, slot, status) => {
            if status.exists {
                app.compare.ask = Some(CompareAsk::Remove {
                    repo,
                    side,
                    slot,
                    status,
                });
            } else {
                app.status = format!("The worktree {} is already gone.", side.path);
            }
        }
        CompareMsg::RemoveConfirm => return remove_confirmed(app),
        CompareMsg::Removed(branch, result) => {
            app.status = match result {
                Ok(()) => format!("Removed {branch} and its worktree."),
                Err(error) => error,
            };
        }
        CompareMsg::CancelAsk => app.compare.ask = None,
        CompareMsg::Cancel => {
            if app
                .compare
                .dialog
                .as_ref()
                .is_some_and(|dialog| !dialog.busy)
            {
                app.compare.dialog = None;
            }
        }
    }
    Task::none()
}
