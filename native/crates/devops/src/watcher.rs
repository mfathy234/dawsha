//! Polls the pull request of each watched session: one gh call per entry per tick, slower while hidden and after failures.

use crate::prflow::{classify_gh_failure, GhProblem};
use crate::transport::CliReply;
use crate::watch::{
    parse_watched_pr, poll_delay_ms, worth_looking, WatchState, DISCOVER_MS, UNAVAILABLE_MS,
};

const MAX_TARGETS: usize = 200;
const POLL_HIDDEN_MS: u64 = 300_000;
const PR_VIEW_FIELDS: &str = "state,closedAt,mergeStateStatus,statusCheckRollup,reviewDecision,url,number,title,isDraft,headRefOid,headRefName,baseRefName";

/// A session whose pull request should be watched.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchTarget {
    pub key: String,
    pub folder: String,
    /// A pull request number already known for this session.
    pub number: Option<u64>,
    pub branch: Option<String>,
}

/// What the host can read for a target without gh: a provider's state, a gh result, or a failed read.
pub enum ProviderRead {
    Provider(Option<Box<WatchState>>),
    Gh(CliReply),
    Failed,
}

/// The outside world the watcher needs: gh, providers, the clock, window visibility and the update sink.
pub trait WatchHost {
    /// Runs `gh` with the given arguments in the folder, with the default limit.
    fn run_gh(&self, cwd: &str, args: &[String]) -> CliReply;
    /// Reads the target from a provider other than GitHub, when one applies.
    fn read(&self, target: &WatchTarget) -> Option<ProviderRead>;
    /// The known project folder for a path, or None when it is not a project.
    fn known(&self, folder: &str) -> Option<String>;
    /// The current time in milliseconds.
    fn now_ms(&self) -> u64;
    /// Whether the Dawsha window is visible.
    fn visible(&self) -> bool;
    /// Receives a change of state for one key.
    fn emit(&self, update: WatchUpdate);
}

/// A change of state for one watched session. `state` is None when no pull request is known.
#[derive(Clone, Debug, PartialEq)]
pub struct WatchUpdate {
    pub key: String,
    pub state: Option<WatchState>,
}

#[derive(Clone, Debug)]
struct Entry {
    folder: String,
    number: Option<u64>,
    requested: Option<u64>,
    branch: Option<String>,
    failures: u32,
    next_at: u64,
    last_poll_at: Option<u64>,
    done: bool,
    shown: String,
}

/// Polls watched sessions. Each tick polls every due entry once, and never two entries for the same pull request.
pub struct PrWatcher<H: WatchHost> {
    host: H,
    entries: std::collections::BTreeMap<String, Entry>,
}

fn signature(state: Option<&WatchState>) -> String {
    match state {
        Some(state) => format!("{state:?}"),
        None => "null".into(),
    }
}

impl<H: WatchHost> PrWatcher<H> {
    /// Creates a watcher with no entries.
    pub fn new(host: H) -> Self {
        Self {
            host,
            entries: std::collections::BTreeMap::new(),
        }
    }

    /// The number of watched entries.
    pub fn size(&self) -> usize {
        self.entries.len()
    }

    /// Makes the entries match the targets the renderer lists, keeping state for unchanged ones.
    pub fn sync(&mut self, targets: &[WatchTarget]) {
        let mut wanted: Vec<(WatchTarget, String)> = Vec::new();
        for target in targets.iter().take(MAX_TARGETS) {
            if let Some(folder) = self.host.known(&target.folder) {
                wanted.push((target.clone(), folder));
            }
        }
        let keys: Vec<String> = wanted.iter().map(|(t, _)| t.key.clone()).collect();
        self.entries.retain(|key, _| keys.contains(key));
        for (target, folder) in wanted {
            let earlier = self.entries.get(&target.key).cloned();
            if let Some(earlier) = &earlier {
                if earlier.folder == folder
                    && earlier.branch == target.branch
                    && earlier.requested == target.number
                {
                    continue;
                }
            }
            let shown = earlier
                .as_ref()
                .map_or("null".to_owned(), |e| e.shown.clone());
            let entry = Entry {
                folder: folder.clone(),
                number: target.number,
                requested: target.number,
                branch: target.branch.clone(),
                failures: 0,
                next_at: 0,
                last_poll_at: None,
                done: false,
                shown,
            };
            self.entries.insert(target.key.clone(), entry);
            if let Some(earlier) = earlier {
                if earlier.folder != folder || earlier.branch != target.branch {
                    self.show(&target.key, None);
                }
            }
        }
    }

    /// Makes a watched entry due at once.
    pub fn refresh(&mut self, key: &str) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.next_at = 0;
            entry.done = false;
        }
    }

    /// Polls every due entry once, skipping a second entry for a pull request already polled this tick.
    pub fn tick(&mut self) {
        let now = self.host.now_ms();
        let visible = self.host.visible();
        let mut claimed = std::collections::BTreeSet::new();
        let due: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                !entry.done
                    && now >= entry.next_at
                    && (visible
                        || entry
                            .last_poll_at
                            .is_none_or(|last| now.saturating_sub(last) >= POLL_HIDDEN_MS))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let Some(entry) = self.entries.get(&key) else {
                continue;
            };
            let gate = format!(
                "{}#{}",
                entry.folder,
                entry
                    .number
                    .map(|n| n.to_string())
                    .or_else(|| entry.branch.clone())
                    .unwrap_or_default()
            );
            if claimed.insert(gate) {
                self.poll(&key, visible);
            }
        }
    }

    fn show(&mut self, key: &str, state: Option<WatchState>) {
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        let text = signature(state.as_ref());
        if text == entry.shown {
            return;
        }
        entry.shown = text;
        self.host.emit(WatchUpdate {
            key: key.to_owned(),
            state,
        });
    }

    fn poll(&mut self, key: &str, visible: bool) {
        let now = self.host.now_ms();
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        entry.last_poll_at = Some(now);
        let target = WatchTarget {
            key: key.to_owned(),
            folder: entry.folder.clone(),
            number: entry.requested,
            branch: entry.branch.clone(),
        };
        match self.host.read(&target) {
            Some(ProviderRead::Provider(state)) => {
                let Some(entry) = self.entries.get_mut(key) else {
                    return;
                };
                entry.failures = 0;
                entry.number = state.as_ref().map(|s| s.number).or(entry.requested);
                entry.next_at = now
                    + if state.is_some() {
                        poll_delay_ms(visible, 0)
                    } else {
                        DISCOVER_MS
                    };
                self.show(key, state.map(|boxed| *boxed));
            }
            Some(ProviderRead::Failed) => self.fail(key, visible),
            Some(ProviderRead::Gh(run)) => self.settle(key, &run, visible),
            None => {
                let args = self.view_args(key);
                let run = self.host.run_gh(&target.folder, &args);
                self.settle(key, &run, visible);
            }
        }
    }

    fn view_args(&self, key: &str) -> Vec<String> {
        let mut args = vec!["pr".to_owned(), "view".to_owned()];
        if let Some(number) = self.entries.get(key).and_then(|e| e.number) {
            args.push(number.to_string());
        }
        args.push("--json".into());
        args.push(PR_VIEW_FIELDS.into());
        args
    }

    fn fail(&mut self, key: &str, visible: bool) {
        let now = self.host.now_ms();
        if let Some(entry) = self.entries.get_mut(key) {
            entry.failures += 1;
            entry.next_at = now + poll_delay_ms(visible, entry.failures);
        }
    }

    fn settle(&mut self, key: &str, run: &CliReply, visible: bool) {
        let now = self.host.now_ms();
        if run.missing {
            self.later(key, now + UNAVAILABLE_MS);
            self.show(key, None);
            return;
        }
        let state = if run.ok {
            parse_watched_pr(&run.stdout)
        } else {
            None
        };
        if let Some(state) = state.clone() {
            let accepted = self.entries.get(key).is_some_and(|entry| {
                entry.requested.is_some()
                    || (worth_looking(Some(&state.head_ref))
                        && entry
                            .branch
                            .as_deref()
                            .is_none_or(|b| b.is_empty() || b == state.head_ref))
            });
            if accepted {
                if let Some(entry) = self.entries.get_mut(key) {
                    entry.failures = 0;
                    entry.number = Some(state.number);
                    entry.done = state.phase == "merged" || state.phase == "closed";
                    entry.next_at = now + poll_delay_ms(visible, 0);
                }
                self.show(key, Some(state));
                return;
            }
        }
        let problem = if run.ok {
            Some(GhProblem::NoPr)
        } else {
            classify_gh_failure(&run.message)
        };
        match problem {
            Some(GhProblem::NoPr) => {
                let unknown = self.entries.get(key).is_some_and(|e| e.number.is_none());
                self.later(
                    key,
                    now + if unknown {
                        DISCOVER_MS
                    } else {
                        poll_delay_ms(visible, 0)
                    },
                );
                if unknown {
                    self.show(key, None);
                }
            }
            Some(_) => {
                self.later(key, now + UNAVAILABLE_MS);
                self.show(key, None);
            }
            None => self.fail(key, visible),
        }
    }

    fn later(&mut self, key: &str, at: u64) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.next_at = at;
        }
    }
}
