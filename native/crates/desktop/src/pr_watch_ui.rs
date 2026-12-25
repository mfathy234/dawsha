//! The pull request state of the agent sessions: the states the worker reported, which sessions have merge-when-green armed,
//! the Fix CI and merge rules, and the words the pane headers and the merge confirm show. Pure, so the rules are tested
//! without a window or a worker.

use crate::pr_tidy::TidyPlan;
use crate::pr_watch::{WatchCommand, WatchWorker};
use dawsha_core::ids::SessionId;
use dawsha_devops::watch::{WatchCheck, WatchState};
use dawsha_devops::watch_text::pr_notice;
use dawsha_devops::watcher::{WatchTarget, WatchUpdate};
use dawsha_system::NotificationText;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// The merge command a session's merge runs, as Dawsha 1's default: squash, with the number and commit filled in.
pub const MERGE_COMMAND: &str = "gh pr merge <n> --squash";
/// The title of the merge-when-green confirm, as the Delivery page words it.
pub const MERGE_TITLE: &str = "Merge when the checks pass?";
/// The label of the Fix CI entry of the pull request menu.
pub const FIX_CI_LABEL: &str = "Fix CI";

/// A session's merge the user agreed to. It runs once, when the pull request is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Armed {
    pub key: String,
    pub folder: String,
    pub number: u64,
}

/// The question the merge-when-green confirm asks, naming the pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeAsk {
    pub key: String,
    pub folder: String,
    pub number: u64,
    pub body: String,
    pub confirm_label: String,
}

/// The confirmation shown before enabling tidy after merge for a project folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TidyAsk {
    /// Watched session receiving the setting.
    pub key: String,
    /// Main checkout used as the setting key.
    pub folder: String,
    /// Pull request the setting was requested from.
    pub number: u64,
    /// Session title shown in the confirmation.
    pub title: String,
}

/// The session pull request state the window keeps: the reported states, armed merges, and the work in flight.
#[derive(Default)]
pub struct PrWatchState {
    pub worker: Option<WatchWorker>,
    pub failure: Option<String>,
    pub states: BTreeMap<String, WatchState>,
    pub armed: BTreeMap<String, Armed>,
    pub fixing: BTreeSet<String>,
    /// Sessions being tidied after their pull request ended.
    pub tidying: BTreeMap<String, Tidy>,
    /// The main checkout of each session folder read so far: the key of the project's pull request settings.
    pub projects: BTreeMap<String, String>,
    /// Session folders whose main checkout is being read.
    pub reading: BTreeSet<String>,
    /// Pull requests seen open in this run, by session and number.
    pub seen_open: BTreeSet<(String, u64)>,
    /// Pull requests a tidy was already tried for, by session and number.
    pub tidy_tried: BTreeSet<(String, u64)>,
    /// Sessions whose process has ended since the last look.
    pub exited: BTreeSet<String>,
    /// Sessions with typed text that has not been sent.
    pub typed: BTreeSet<SessionId>,
    /// The session whose pull request menu is open.
    pub menu: Option<String>,
    /// Sessions that fix failed checks by themselves, with the commit each was last sent for.
    pub fix_auto: BTreeMap<String, String>,
    /// The merge command being edited, with the project it belongs to.
    pub command_edit: Option<CommandEdit>,
    /// When the automatic actions were last looked at.
    pub looked_at: Option<Instant>,
    pub ask: Option<MergeAsk>,
    /// Project tidy setting awaiting confirmation.
    pub tidy_ask: Option<TidyAsk>,
    pub sent: Vec<WatchTarget>,
    /// The commit each session's merge last ran on, so a merge is tried once per commit and again after a new push.
    pub tried: BTreeMap<String, String>,
    /// The newest pull request link of each session that printed or opened one.
    pub links: BTreeMap<String, PrLink>,
}

/// A pull request link a session holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrLink {
    pub number: u64,
    pub url: String,
    /// Watched by number, or shown only; `None` while the folder's repository is being read.
    pub watched: Option<bool>,
}

/// The merge command being edited in its dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandEdit {
    /// The session the menu was opened on.
    pub key: String,
    /// The project the command is saved for.
    pub project: String,
    /// The pull request number used to check the command.
    pub number: u64,
    /// The text in the box.
    pub text: String,
    /// Why the text cannot be saved.
    pub error: Option<String>,
}

/// One session's tidy-up: checked first, then the session is ended, then the worktree is removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tidy {
    /// The pull request that ended.
    pub number: u64,
    /// Whether it was merged rather than closed.
    pub merged: bool,
    /// Set once the check passed and the session was told to end.
    pub ending: Option<(Instant, TidyPlan)>,
}

/// A message of the pane headers, the pull request menu and its dialogs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrWatchMsg {
    /// Open or close a session's pull request menu.
    ToggleMenu(String),
    /// Close the menu.
    CloseMenu,
    /// Open the pull request in the browser.
    OpenInBrowser(String),
    Fix(String),
    /// Turn automatic Fix CI on or off for a session.
    ToggleFixAuto(String),
    AskMerge(String),
    ConfirmMerge,
    CancelAsk,
    DisarmMerge(String),
    /// Edit the project's merge command.
    EditCommand(String),
    CommandText(String),
    SaveCommand,
    CancelCommand,
    /// Ask before enabling tidy after merge for a session's project.
    AskTidy(String),
    /// Disable tidy after merge for a project.
    DisableTidy(String),
    /// Enable tidy after the named confirmation was shown.
    ConfirmTidy,
    /// Close the tidy confirmation without changing settings.
    CancelTidy,
    /// The main checkout of a session folder was read.
    Rooted {
        folder: String,
        project: Option<String>,
    },
    /// The folder's `origin` was read for a session's new pull request link.
    Linked {
        key: String,
        url: String,
        origin: Option<String>,
    },
    /// Look at the automatic actions: tidy-up and Fix CI.
    Due,
    /// The dry run of a tidy finished.
    TidyChecked {
        key: String,
        number: u64,
        result: Result<TidyPlan, String>,
    },
    /// The worktree removal after the session ended finished.
    TidyRemoved {
        name: String,
        number: u64,
        merged: bool,
        result: Result<(), String>,
    },
}

/// One row of the pull request menu. `press` is None for a row that cannot be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuRow {
    Entry {
        label: String,
        detail: Option<String>,
        checked: bool,
        press: Option<PrWatchMsg>,
    },
    Separator,
}

/// What the menu needs to know about the session and its project.
#[derive(Clone, Debug, Default)]
pub struct MenuState {
    pub fix_auto: bool,
    pub fixing: bool,
    pub armed: bool,
    pub tidy: bool,
    pub command: String,
    pub project: String,
}

fn entry(label: &str, detail: Option<String>, checked: bool, press: Option<PrWatchMsg>) -> MenuRow {
    MenuRow::Entry {
        label: label.to_string(),
        detail,
        checked,
        press,
    }
}

/// The menu of a session's pull request button: the entries, order, details and states of the Dawsha 1 menu.
pub fn menu_rows(key: &str, state: &WatchState, menu: &MenuState) -> Vec<MenuRow> {
    let owned = || key.to_string();
    let open = entry(
        &format!("Go to PR #{}", state.number),
        Some("Opens in your browser".to_string()),
        false,
        Some(PrWatchMsg::OpenInBrowser(owned())),
    );
    if state.phase == "link" {
        let note = "Status is available for connected GitHub and Azure DevOps projects.";
        return vec![
            open,
            entry("Status is not shown", Some(note.to_string()), false, None),
        ];
    }
    if is_azure(state) {
        return vec![open];
    }
    let failing = state.failed_count > 0;
    let fix_detail = if failing {
        "Send the failed checks to the session"
    } else {
        "No check is failing"
    };
    let merge = if menu.armed {
        PrWatchMsg::DisarmMerge(owned())
    } else {
        PrWatchMsg::AskMerge(owned())
    };
    let tidy = if menu.tidy {
        PrWatchMsg::DisableTidy(menu.project.clone())
    } else {
        PrWatchMsg::AskTidy(owned())
    };
    vec![
        open,
        MenuRow::Separator,
        entry(
            FIX_CI_LABEL,
            Some(fix_detail.to_string()),
            false,
            (failing && !menu.fixing).then(|| PrWatchMsg::Fix(owned())),
        ),
        entry(
            "Fix CI automatically",
            Some("Once for each failing commit".to_string()),
            menu.fix_auto,
            Some(PrWatchMsg::ToggleFixAuto(owned())),
        ),
        MenuRow::Separator,
        entry(
            "Merge when green",
            Some(menu.command.replace("<n>", &state.number.to_string())),
            menu.armed,
            Some(merge),
        ),
        entry(
            "Change the merge command",
            None,
            false,
            Some(PrWatchMsg::EditCommand(owned())),
        ),
        MenuRow::Separator,
        entry(
            "Tidy up after a merge",
            Some("Close the session and its worktree".to_string()),
            menu.tidy,
            Some(tidy),
        ),
    ]
}

/// The state merge-when-green judges: an administrator's merge does not wait for the review.
pub fn with_admin(state: &WatchState, admin: bool) -> WatchState {
    let mut judged = state.clone();
    if admin && judged.phase == "waiting" {
        judged.phase = "ready".into();
    }
    judged
}

/// Where the menu goes: under its pane's header, at the pane's right edge, and never outside the terminal area.
pub fn menu_position(pane: (f32, f32, f32), area: (f32, f32), menu: (f32, f32)) -> (f32, f32) {
    let (x, y, width) = pane;
    let left = (x + width - menu.0 - crate::ui::tokens::SP2)
        .min(area.0 - menu.0)
        .max(0.0);
    let top = (y + crate::theme::PANE_HEADER)
        .min(area.1 - menu.1)
        .max(0.0);
    (left, top)
}

/// Whether the set of project keys holds `project`, comparing as Windows paths.
pub fn has_project(set: &BTreeSet<String>, project: &str) -> bool {
    set.iter().any(|item| crate::recent::same(item, project))
}

/// Keeps track of the sessions that hold typed text which has not been sent. Terminal reports (escape sequences other
/// than a paste) change nothing; Enter, Ctrl+C and Ctrl+U clear the line.
pub fn note_input(typed: &mut BTreeSet<SessionId>, session: SessionId, bytes: &[u8]) {
    if bytes.iter().any(|byte| matches!(byte, b'\r' | 0x03 | 0x15)) {
        typed.remove(&session);
    } else if !bytes.is_empty() && (bytes[0] != 0x1b || bytes.starts_with(b"\x1b[200~")) {
        typed.insert(session);
    }
}

/// Whether a provider is one the session watch leaves alone: Azure DevOps has no gh pull request to read.
fn is_azure(state: &WatchState) -> bool {
    state.provider.as_deref() == Some("azure")
}

/// The failed checks to send to the session, when the pull request has any and can be fixed from Dawsha.
pub fn fix_failed(state: Option<&WatchState>) -> Option<Vec<WatchCheck>> {
    let state = state?;
    (state.failed_count > 0 && !is_azure(state) && !state.failed.is_empty())
        .then(|| state.failed.clone())
}

/// Whether merge-when-green can be armed: the pull request is open and the provider is GitHub.
pub fn can_merge(state: Option<&WatchState>) -> bool {
    state.is_some_and(|state| state.state == "OPEN" && state.phase != "link" && !is_azure(state))
}

/// The confirm copy for merge-when-green on a session's pull request.
pub fn merge_ask(key: &str, folder: &str, state: &WatchState) -> MergeAsk {
    let shown = MERGE_COMMAND.replace("<n>", &state.number.to_string());
    MergeAsk {
        key: key.to_string(),
        folder: folder.to_string(),
        number: state.number,
        body: format!(
            "Once every check passes and GitHub says it can be merged, Dawsha will run \"{shown}\" for PR #{} in {folder}. It never force-pushes.",
            state.number
        ),
        confirm_label: format!("Merge PR #{} when green", state.number),
    }
}

/// Whether an armed merge should run now: its pull request is open and ready on the commit it has now.
pub fn merge_is_due(armed: &Armed, state: Option<&WatchState>) -> bool {
    state.is_some_and(|state| {
        state.number == armed.number && state.state == "OPEN" && state.phase == "ready"
    })
}

/// Whether an armed merge runs now: it is ready, and it has not been tried on the commit the pull request has now.
pub fn merge_due(armed: &Armed, state: Option<&WatchState>, tried: Option<&str>) -> bool {
    merge_is_due(armed, state)
        && state.is_some_and(|state| {
            !state.head_sha.is_empty() && Some(state.head_sha.as_str()) != tried
        })
}

/// Whether an armed merge must be disarmed: its pull request closed or merged elsewhere, or is gone from the watch.
pub fn disarm_needed(armed: &Armed, state: Option<&WatchState>) -> bool {
    state.is_none_or(|state| state.number != armed.number || state.state != "OPEN")
}

/// The watch target for a session: the folder it runs in, with the pull request found from its branch.
pub fn target(key: &str, folder: &str) -> WatchTarget {
    WatchTarget {
        key: key.to_string(),
        folder: folder.to_string(),
        number: None,
        branch: None,
    }
}

/// The sentence for a merge that was disarmed because its pull request is no longer open.
pub fn disarmed_text(number: u64) -> String {
    format!("PR #{number} closed or merged elsewhere, so its merge was cancelled.")
}

/// Applies one update from the worker: the state of a session's pull request, or none when it has none now.
/// Returns the armed merge it disarms, if the update closed its pull request.
pub fn apply_update(state: &mut PrWatchState, update: WatchUpdate) -> Option<Armed> {
    match update.state {
        Some(next) => {
            state.states.insert(update.key.clone(), next);
        }
        None => {
            state.states.remove(&update.key);
        }
    }
    let armed = state.armed.get(&update.key)?;
    if disarm_needed(armed, state.states.get(&update.key)) {
        return state.armed.remove(&update.key);
    }
    None
}

/// Forgets the states and armed merges of sessions that are gone, so a closed pane leaves nothing behind.
pub fn forget_missing(state: &mut PrWatchState, alive: &BTreeSet<String>) {
    state.states.retain(|key, _| alive.contains(key));
    state.armed.retain(|key, _| alive.contains(key));
    state.fixing.retain(|key| alive.contains(key));
    state
        .tidying
        .retain(|key, tidy| tidy.ending.is_some() || alive.contains(key));
    state.seen_open.retain(|(key, _)| alive.contains(key));
    state.tidy_tried.retain(|(key, _)| alive.contains(key));
    state.fix_auto.retain(|key, _| alive.contains(key));
    state.tried.retain(|key, _| alive.contains(key));
    state.links.retain(|key, _| alive.contains(key));
}

/// Sends the watch targets when they changed since the last send. Returns false when the worker has stopped.
pub fn sync_targets(state: &mut PrWatchState, targets: Vec<WatchTarget>) -> bool {
    if state.sent == targets {
        return true;
    }
    let sent = match state.worker.as_ref() {
        Some(worker) => worker.send(WatchCommand::Sync(targets.clone())),
        None => false,
    };
    state.sent = targets;
    sent
}

/// The Fix CI command for a session, when its pull request has failed checks and no fix is already running.
pub fn fix_command(state: &mut PrWatchState, key: &str, folder: &str) -> Option<WatchCommand> {
    if state.fixing.contains(key) {
        return None;
    }
    let watched = state.states.get(key);
    let failed = fix_failed(watched)?;
    let number = watched?.number;
    state.fixing.insert(key.to_string());
    Some(WatchCommand::Fix {
        key: key.to_string(),
        folder: folder.to_string(),
        number,
        failed,
    })
}

/// The merge command for an armed session whose pull request is due now, with the commit it has now.
pub fn merge_command(
    armed: &Armed,
    state: Option<&WatchState>,
    tried: Option<&str>,
) -> Option<WatchCommand> {
    if !merge_due(armed, state, tried) {
        return None;
    }
    let head_sha = state?.head_sha.clone();
    Some(WatchCommand::Merge {
        key: armed.key.clone(),
        folder: armed.folder.clone(),
        number: armed.number,
        head_sha,
        command: MERGE_COMMAND.to_string(),
    })
}

/// The toast for a pull request whose phase changed since the last read (Dawsha 1's notice rule). Nothing is shown when the
/// pull request was not seen before, so the first read never announces.
pub fn notice_text(
    before: Option<&str>,
    state: &WatchState,
    attribution: &str,
) -> Option<NotificationText> {
    let notice = pr_notice(before, state)?;
    Some(NotificationText {
        title: notice.title,
        body: notice.body,
        attribution: attribution.to_string(),
    })
}
