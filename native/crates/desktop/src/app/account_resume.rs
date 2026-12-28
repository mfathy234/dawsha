//! Restarting Claude tabs after a switch: each new session takes its old pane's place, and one that
//! does not start is kept so it can be tried again.

use super::panes::resize_all;
use super::{position, App};
use crate::account_resume::{restore_resume_flags, RestoreTab};
use crate::pane::{name_panes, Kind};
use crate::panel::{ClaudeResumeTab, FailedResume, PendingResume};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use std::time::{Duration, Instant};

/// How long a restarted session may take to show up.
const START_WAIT: Duration = Duration::from_secs(20);

pub(super) fn running_claude_tabs(app: &App) -> Vec<ClaudeResumeTab> {
    app.panes
        .iter()
        .filter(|pane| pane.kind == Kind::Claude && !pane.ended())
        .map(|pane| ClaudeResumeTab {
            session: pane.snapshot.session,
            conversation: pane.agent_session.clone(),
            cwd: pane
                .launch
                .as_ref()
                .map(|launch| launch.cwd.clone())
                .filter(|cwd| !cwd.is_empty())
                .or_else(|| app.settings.folder.clone())
                .unwrap_or_default(),
        })
        .collect()
}

/// Ends each Claude session and starts it again on the conversation it runs now.
pub(super) fn restart_account_tabs(app: &mut App, tabs: Vec<ClaudeResumeTab>) {
    let open: Vec<ClaudeResumeTab> = tabs
        .into_iter()
        .filter_map(|tab| {
            let pane = &app.panes[position(app, tab.session)?];
            let conversation = pane.agent_session.clone().or(tab.conversation.clone());
            Some(ClaudeResumeTab {
                conversation,
                ..tab
            })
        })
        .collect();
    let folders: Vec<RestoreTab> = open
        .iter()
        .map(|tab| RestoreTab {
            session_id: tab.conversation.clone(),
            folder: tab.cwd.clone(),
        })
        .collect();
    for (tab, resume) in open.into_iter().zip(restore_resume_flags(&folders)) {
        let args = match &tab.conversation {
            Some(conversation) => {
                dawsha_agents::scan::resume_args(dawsha_agents::scan::Agent::Claude, conversation)
            }
            None if resume => vec!["--continue".to_string()],
            None => Vec::new(),
        };
        app.send(Message::Kill {
            session: tab.session,
        });
        start(app, tab.session, tab.cwd, tab.conversation, args);
    }
}

fn start(
    app: &mut App,
    old: SessionId,
    cwd: String,
    conversation: Option<String>,
    args: Vec<String>,
) {
    let launcher = super::LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == Kind::Claude);
    let capped = capped(app, old);
    let command = launcher.and_then(|index| {
        super::launch::spawn_capped(app, index, args.clone(), cwd.clone(), None, capped)
    });
    match command {
        Some(command) => app.panel.accounts.resuming.push(PendingResume {
            old,
            cwd,
            conversation,
            args,
            command,
            since: Instant::now(),
        }),
        None => app.panel.accounts.resume_failed.push(FailedResume {
            old,
            cwd,
            conversation,
            args,
            reason: "Claude Code's launcher is unavailable.".into(),
        }),
    }
}

/// Whether the program of `session` may only be started again without full access.
fn capped(app: &App, session: SessionId) -> bool {
    app.panes
        .iter()
        .any(|p| p.snapshot.session == session && (p.handed || p.capped))
}

/// Starts an ended pane's program again in its place, on the same conversation where the agent can.
pub(super) fn restart_pane(app: &mut App, i: usize) {
    let pane = &app.panes[i];
    let (session, kind) = (pane.snapshot.session, pane.kind);
    let conversation = pane.agent_session.clone();
    let cwd = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .or_else(|| pane.folder.clone())
        .unwrap_or_default();
    let Some(index) = super::LAUNCHERS
        .iter()
        .position(|(each, _, _)| *each == kind)
    else {
        return;
    };
    let scan = dawsha_agents::scan::Agent::Claude;
    let args = match (kind, &conversation) {
        (Kind::Claude, Some(id)) => dawsha_agents::scan::resume_args(scan, id),
        (Kind::Claude, None) => vec!["--continue".to_string()],
        (Kind::Codex, Some(id)) => {
            dawsha_agents::scan::resume_args(dawsha_agents::scan::Agent::Codex, id)
        }
        (Kind::Antigravity, Some(id)) => {
            dawsha_agents::scan::resume_args(dawsha_agents::scan::Agent::Agy, id)
        }
        _ => Vec::new(),
    };
    let capped = capped(app, session);
    app.send(Message::Kill { session });
    let spawned = super::launch::spawn_capped(app, index, args.clone(), cwd.clone(), None, capped);
    if let Some(command) = spawned {
        app.panel.accounts.resuming.push(PendingResume {
            old: session,
            cwd,
            conversation,
            args,
            command,
            since: Instant::now(),
        });
    }
}

/// Puts the pane just added for a restarted tab where the old one was. `focused` was in focus before it.
/// Returns whether the pane was one of those.
pub(super) fn adopt(app: &mut App, focused: Option<SessionId>) -> bool {
    let Some(new) = app.panes.last() else {
        return false;
    };
    let session = new.snapshot.session;
    let cwd = new.launch.as_ref().map(|launch| launch.cwd.as_str());
    let command = app.commands.get(&session);
    let Some(found) =
        app.panel.accounts.resuming.iter().position(|pending| {
            Some(&pending.command) == command && cwd == Some(pending.cwd.as_str())
        })
    else {
        return false;
    };
    let pending = app.panel.accounts.resuming.remove(found);
    let Some(old) = position(app, pending.old) else {
        return true;
    };
    let Some(mut pane) = app.panes.pop() else {
        return true;
    };
    pane.rank = app.panes[old].rank;
    pane.agent_session = pending.conversation;
    pane.mine = app.panes[old].mine.clone();
    pane.handed = app.panes[old].handed;
    pane.capped = app.panes[old].handed || app.panes[old].capped;
    carry_opener(app, pending.old, &pane);
    super::chat_switch::renamed(app, pending.old, pane.snapshot.session);
    super::care::forget(app, old);
    app.panes[old] = pane;
    super::care::persist(app, old);
    let focus = focused.filter(|focus| *focus != pending.old);
    app.focused = focus.and_then(|focus| position(app, focus)).unwrap_or(old);
    name_panes(&mut app.panes);
    resize_all(app);
    true
}

/// The new pane keeps who opened the old one, and the panes the old one opened stay its own.
fn carry_opener(app: &mut App, old: SessionId, pane: &crate::pane::Pane) {
    let new = pane.snapshot.session;
    let (by_old, by_new) = (old.0.to_string(), new.0.to_string());
    let kept = position(app, old)
        .and_then(|i| app.panes[i].launch.as_ref())
        .map(|launch| super::files::scm::baseline_key(old, launch.started_at))
        .and_then(|key| app.settings.agent_opened.get(&key).cloned());
    if app.settings.agent_opened.values().any(|o| o.by == by_old) {
        super::change_settings(app, |settings| {
            for opened in settings.agent_opened.values_mut() {
                if opened.by == by_old {
                    opened.by = by_new.clone();
                }
            }
        });
    }
    let Some(kept) = kept else { return };
    match &pane.launch {
        Some(launch) => {
            let key = super::files::scm::baseline_key(new, launch.started_at);
            super::change_settings(app, |settings| {
                settings.agent_opened.insert(key, kept);
            });
        }
        None => app.panel.accounts.openers.push((new, kept)),
    }
}

/// Saves a carried opener once the supervisor has said when the new program started.
pub(super) fn started(app: &mut App, session: SessionId, started_at: u64) {
    let openers = &mut app.panel.accounts.openers;
    let Some(at) = openers.iter().position(|(id, _)| *id == session) else {
        return;
    };
    let (_, kept) = openers.remove(at);
    let key = super::files::scm::baseline_key(session, started_at);
    super::change_settings(app, |settings| {
        settings.agent_opened.insert(key, kept);
    });
}

/// A supervisor notice that says a session did not start moves the tab it was for to the failed list.
pub(super) fn start_refused(app: &mut App, notice: &str) {
    let resuming = &app.panel.accounts.resuming;
    let found = if notice.starts_with("Could not start ") {
        (!resuming.is_empty()).then_some(0)
    } else if notice.starts_with("The folder ") {
        resuming
            .iter()
            .position(|pending| !pending.cwd.is_empty() && notice.contains(&pending.cwd))
    } else {
        None
    };
    if let Some(found) = found {
        let pending = app.panel.accounts.resuming.remove(found);
        fail(app, pending, notice.to_string());
    }
}

/// Gives up on restarts that never showed up. Costs nothing while none is waiting.
pub(super) fn resume_timeouts(app: &mut App, now: Instant) {
    while let Some(late) = app
        .panel
        .accounts
        .resuming
        .iter()
        .position(|pending| now.saturating_duration_since(pending.since) >= START_WAIT)
    {
        let pending = app.panel.accounts.resuming.remove(late);
        fail(app, pending, "It did not start in time.".into());
    }
}

fn fail(app: &mut App, pending: PendingResume, reason: String) {
    app.panel.accounts.resume_failed.push(FailedResume {
        old: pending.old,
        cwd: pending.cwd,
        conversation: pending.conversation,
        args: pending.args,
        reason,
    });
}

/// Tries the first failed restart again.
pub(super) fn retry_resume(app: &mut App) {
    if app.panel.accounts.resume_failed.is_empty() {
        return;
    }
    let failed = app.panel.accounts.resume_failed.remove(0);
    start(
        app,
        failed.old,
        failed.cwd,
        failed.conversation,
        failed.args,
    );
}
