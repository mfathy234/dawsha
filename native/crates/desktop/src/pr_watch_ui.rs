//! The pull request state of the agent sessions: the states the worker reported, which sessions have merge-when-green armed,
//! the Fix CI and merge rules, and the words the pane headers and the merge confirm show. Pure, so the rules are tested
//! without a window or a worker.

use crate::pr_watch::{WatchCommand, WatchWorker};
use dawsha_devops::watch::{WatchCheck, WatchState};
use dawsha_devops::watch_text::pr_notice;
use dawsha_devops::watcher::{WatchTarget, WatchUpdate};
use dawsha_system::NotificationText;
use std::collections::{BTreeMap, BTreeSet};

/// The merge command a session's merge runs, as Electron's default: squash, with the number and commit filled in.
pub const MERGE_COMMAND: &str = "gh pr merge <n> --squash";
/// The title of the merge-when-green confirm, as the Delivery page words it.
pub const MERGE_TITLE: &str = "Merge when the checks pass?";
/// The label of the Fix CI button on a pane header.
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
    /// Project folder used as the setting key.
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
    /// Sessions already scheduled for tidy after their pull request ended.
    pub tidying: BTreeSet<String>,
    pub ask: Option<MergeAsk>,
    /// Project tidy setting awaiting confirmation.
    pub tidy_ask: Option<TidyAsk>,
    pub sent: Vec<WatchTarget>,
    /// The commit each session's merge last ran on, so a merge is tried once per commit and again after a new push.
    pub tried: BTreeMap<String, String>,
}

/// A message of the pane headers and the merge confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrWatchMsg {
    /// Refresh this session's pull request now.
    Refresh(String),
    Fix(String),
    AskMerge(String),
    ConfirmMerge,
    CancelAsk,
    DisarmMerge(String),
    /// Ask before enabling tidy after merge for a session's project.
    AskTidy(String),
    /// Disable tidy after merge for a project.
    DisableTidy(String),
    /// Enable tidy after the named confirmation was shown.
    ConfirmTidy,
    /// Close the tidy confirmation without changing settings.
    CancelTidy,
    /// Result of safely removing a terminal session's worktree.
    TidyFinished {
        /// Watched session key.
        key: String,
        /// Pull request number that ended.
        number: u64,
        /// Safe worktree result.
        result: Result<bool, String>,
    },
}

/// The visible pane header actions for one watched pull request.
pub fn header_actions(
    key: &str,
    folder: &str,
    state: Option<&WatchState>,
    tidy_enabled: bool,
) -> Vec<(String, PrWatchMsg)> {
    let Some(state) = state else {
        return Vec::new();
    };
    let mut actions = vec![("Refresh".to_string(), PrWatchMsg::Refresh(key.to_string()))];
    if fix_failed(Some(state)).is_some() {
        actions.push((FIX_CI_LABEL.to_string(), PrWatchMsg::Fix(key.to_string())));
    }
    if can_merge(Some(state)) {
        actions.push((
            "Merge when green".to_string(),
            PrWatchMsg::AskMerge(key.to_string()),
        ));
    }
    if !is_azure(state) {
        actions.push((
            if tidy_enabled {
                "Tidy up after a merge: On".to_string()
            } else {
                "Tidy up after a merge".to_string()
            },
            if tidy_enabled {
                PrWatchMsg::DisableTidy(folder.to_string())
            } else {
                PrWatchMsg::AskTidy(key.to_string())
            },
        ));
    }
    actions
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
    state.is_some_and(|state| state.state == "OPEN" && !is_azure(state))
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
    state.tidying.retain(|key| alive.contains(key));
    state.tried.retain(|key, _| alive.contains(key));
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

/// The toast for a pull request whose phase changed since the last read (Electron's notice rule). Nothing is shown when the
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
