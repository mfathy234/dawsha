//! The Releases tab's state, messages and the rules it shows. Nothing here reaches the host.

use crate::release_load::{Read, Unsupported};
use crate::release_store::{Project, Saved};
use chrono::{DateTime, Utc};
use dawsha_devops::release::{check_counts, proposals, tag_of, Version, TOO_MANY_CHECKS};
use dawsha_devops::release_github::Page;
use dawsha_devops::release_run::{Advance, PullState, Run, Step, Verdict};
use iced::widget::text_editor;
use std::collections::BTreeSet;
use std::time::Instant;

const QUIET_MS: i64 = 3 * 60 * 1000;
const SHOWN_LIVE_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone)]
pub enum ReleaseMsg {
    Stored(Box<Saved>),
    Project(String),
    Refresh,
    Loaded {
        request: u64,
        folder: String,
        load: Box<Result<Read, Unsupported>>,
    },
    Pull(u64),
    Version(String),
    DeleteBranch(bool),
    Edit(text_editor::Action),
    AcceptVersion,
    UseSuggestion,
    DismissSuggestion,
    /// The person's press: it only opens the question.
    Press,
    Cancel,
    /// The yes in the dialog, the one way a release starts.
    Confirm,
    Stepped {
        folder: String,
        run: Box<Run>,
        how: Advance,
    },
    /// The step could not even be tried.
    Stuck {
        folder: String,
        why: String,
    },
    /// A draft could not be written. It is only said, and no run stops for it.
    SaveFailed(String),
    Wake(String),
    AskForget,
    Forget,
    ToggleLog,
    Fix,
    Open(String),
    /// A session's question through `dawsha-app`, answered once the project was read.
    Agent(Box<AgentAsk>),
    Answer(
        std::sync::mpsc::Sender<dawsha_cli::Reply>,
        Box<Result<serde_json::Value, String>>,
    ),
}

/// A stopped run as it is asked about again: with the notes the editor shows now.
pub fn resumed(mut run: Run, notes: &str) -> Run {
    run.notes = notes.trim().to_owned();
    run
}

/// What a session asked, kept until there is something to answer from. It can only read or suggest.
#[derive(Debug, Clone)]
pub struct AgentAsk {
    pub folder: String,
    pub want: Want,
    pub reply: std::sync::mpsc::Sender<dawsha_cli::Reply>,
}

#[derive(Debug, Clone)]
pub enum Want {
    Status,
    Draft {
        by: String,
        version: Option<String>,
        notes: String,
    },
}

/// The question before a release goes out.
#[derive(Debug, Clone)]
pub struct Ask {
    pub folder: String,
    pub run: Run,
}

#[derive(Default)]
pub struct ReleaseState {
    pub saved: Option<Saved>,
    /// The folder on screen.
    pub project: Option<String>,
    pub read: Option<(String, Result<Read, Unsupported>)>,
    pub loading: bool,
    pub request: u64,
    pub read_at: Option<Instant>,
    /// The head commit last read and when this window first saw it.
    pub seen_head: Option<(String, i64)>,
    pub chosen_pull: Option<u64>,
    pub notes: text_editor::Content,
    /// The folder whose notes the editor holds; nothing is edited or released until it is the one on screen.
    pub notes_for: Option<String>,
    /// Changed notes not yet written.
    pub dirty: bool,
    pub order: u64,
    pub ask: Option<Ask>,
    pub forget: Option<String>,
    /// The folders whose release is going on in this window. A saved run outside this set stands still.
    pub active: BTreeSet<String>,
    pub show_log: bool,
}

impl ReleaseState {
    pub fn page(&self) -> Option<&Page> {
        match &self.read {
            Some((folder, Ok(read))) if Some(folder) == self.project.as_ref() => Some(&read.page),
            _ => None,
        }
    }

    pub fn kept(&self) -> Project {
        match (&self.saved, &self.project) {
            (Some(saved), Some(folder)) => saved.project(folder),
            _ => Project::default(),
        }
    }

    /// The versions to pick from: the next patch, the next minor, and the one the project already wrote if newer.
    pub fn versions(&self) -> Vec<String> {
        let Some(page) = self.page() else {
            return Vec::new();
        };
        let mut versions = proposals(page.newest_tag.as_deref());
        let newest = page.newest_tag.as_deref().and_then(Version::parse);
        let written = page.manifests.iter().map(|(_, version)| version.clone());
        for extra in written.chain(self.kept().version) {
            let newer = Version::parse(&extra).is_some_and(|v| Some(v) > newest);
            if newer && !versions.contains(&extra) {
                versions.push(extra);
            }
        }
        versions.sort_by_key(|version| Version::parse(version));
        versions
    }

    pub fn version(&self) -> String {
        let versions = self.versions();
        let written = self
            .page()
            .and_then(|page| page.manifests.first())
            .map(|(_, version)| version.clone());
        let next = self
            .page()
            .and_then(|page| proposals(page.newest_tag.as_deref()).into_iter().next());
        self.kept()
            .version
            .into_iter()
            .chain(written)
            .chain(next)
            .find(|version| versions.contains(version))
            .unwrap_or_default()
    }

    /// The manifest that says another version, while the person has not decided.
    pub fn mismatch(&self) -> Option<(String, String)> {
        let version = self.version();
        let (file, written) = self
            .page()?
            .manifests
            .iter()
            .find(|(_, written)| *written != version)?;
        let decided = self.kept().accepted == Some(format!("{version}/{written}"));
        (!decided).then(|| (file.clone(), written.clone()))
    }

    /// Keeps when a head commit was first seen, for a host that gives no time.
    pub fn saw(&mut self, head: &str, now_ms: i64) {
        if self.seen_head.as_ref().is_none_or(|(seen, _)| seen != head) {
            self.seen_head = Some((head.to_owned(), now_ms));
        }
    }

    /// Whether checks may still be on their way: the project has workflows and the head is fresh.
    pub fn waits_for_checks(&self) -> bool {
        let Some(page) = self.page().filter(|page| page.expects_checks) else {
            return false;
        };
        let Some(pull) = &page.pull else {
            return false;
        };
        let seen = self
            .seen_head
            .as_ref()
            .filter(|(head, _)| *head == pull.head_sha)
            .map(|(_, at)| *at);
        !quiet(&pull.updated_at, seen, crate::services::now_millis())
    }

    pub fn standing(&self) -> Standing {
        let Some(page) = self.page() else {
            return Standing::NoPull;
        };
        match &page.pull {
            None => Standing::NoPull,
            Some(pull) => standing_of(pull, self.waits_for_checks(), self.mismatch().is_some()),
        }
    }

    /// The run the tab shows: an unfinished one, or a finished one until another pull request has waited a while.
    pub fn run(&self) -> Option<Run> {
        let run = self.kept().run?;
        let next = self.page().and_then(|page| page.pull.as_ref());
        let now = u64::try_from(crate::services::now_millis()).unwrap_or_default();
        let old = run
            .finished_at
            .is_none_or(|at| now.saturating_sub(at) > SHOWN_LIVE_MS);
        let replaced =
            run.next().is_none() && old && next.is_some_and(|pull| pull.number != run.pr);
        (!replaced).then_some(run)
    }

    pub fn is_active(&self) -> bool {
        self.project
            .as_ref()
            .is_some_and(|folder| self.active.contains(folder))
    }

    /// Whether the editor holds the notes of the folder on screen.
    pub fn notes_filled(&self) -> bool {
        self.project.is_some() && self.notes_for == self.project
    }

    /// The run a press would confirm, only when everything on screen says ready.
    pub fn ready_run(&self) -> Option<Ask> {
        let folder = self.project.clone()?;
        let Some((read_folder, Ok(read))) = &self.read else {
            return None;
        };
        let page = &read.page;
        let pull = page.pull.as_ref()?;
        let version = self.version();
        let notes = self.notes.text().trim().to_owned();
        if *read_folder != folder
            || self.run().is_some_and(|run| run.next().is_some())
            || self.standing() != Standing::Ready
            || Version::parse(&version).is_none()
            || self.saved.is_none()
            || !self.notes_filled()
        {
            return None;
        }
        let run = Run {
            repo: read.repo.clone(),
            pr: pull.number,
            tag: tag_of(&version, page.newest_tag.as_deref()),
            version,
            head_sha: pull.head_sha.clone(),
            branch: pull.head.clone(),
            base: pull.base.clone(),
            notes,
            method: page
                .methods
                .first()
                .cloned()
                .unwrap_or_else(|| "merge".into()),
            delete_branch: self.kept().delete_branch
                && !pull.fork
                && pull.head != page.default_branch,
            workflow: page.workflow,
            expects_checks: self.waits_for_checks(),
            ..Run::default()
        };
        Some(Ask { folder, run })
    }
}

/// Where the open pull request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Ready,
    Running,
    Failed,
    Draft,
    Conflicts,
    Mismatch,
    NoPull,
}

/// Whether a head has been still long enough that no check is coming.
fn quiet(updated_at: &str, first_seen: Option<i64>, now_ms: i64) -> bool {
    stamp_ms(updated_at)
        .or(first_seen)
        .is_some_and(|since| now_ms.saturating_sub(since) > QUIET_MS)
}

fn standing_of(pull: &PullState, waits: bool, mismatch: bool) -> Standing {
    let (_, running, failed) = check_counts(&pull.checks);
    if failed > 0 {
        Standing::Failed
    } else if running > 0 || (waits && pull.checks.is_empty()) {
        Standing::Running
    } else if pull.draft {
        Standing::Draft
    } else if pull.conflicts {
        Standing::Conflicts
    } else if mismatch {
        Standing::Mismatch
    } else {
        Standing::Ready
    }
}

fn counted(n: usize) -> String {
    const WORDS: [&str; 10] = [
        "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
    ];
    n.checked_sub(1)
        .and_then(|at| WORDS.get(at))
        .map_or_else(|| n.to_string(), |word| (*word).to_string())
}

/// The big line and the small one under it, for a page with no run.
pub fn headline(state: &ReleaseState) -> (String, String) {
    let Some(page) = state.page() else {
        return (String::new(), String::new());
    };
    let since = page
        .newest_tag
        .as_deref()
        .map(|tag| tag.trim_start_matches('v').to_owned());
    let Some(pull) = &page.pull else {
        let last = since.map_or(String::new(), |v| format!(" The newest release is {v}."));
        let words = format!("No open pull request into {}.{last}", page.default_branch);
        return ("Nothing to release".to_owned(), words);
    };
    let (_, running, failed) = check_counts(&pull.checks);
    let version = state.version();
    let sub = match state.standing() {
        Standing::Ready => ready_words(&pull.title, page.fixes, since),
        Standing::Running if pull.checks.iter().any(|c| c.name == TOO_MANY_CHECKS) => {
            "There are more than 500 checks, more than Dawsha reads.".to_owned()
        }
        Standing::Running if running == 0 => "The checks have not started yet.".to_owned(),
        Standing::Running if running == 1 => "One check is still running".to_owned(),
        Standing::Running => format!("{} checks are still running", counted(running)),
        Standing::Failed if failed == 1 => {
            "One check fails. The release waits until it passes.".to_owned()
        }
        Standing::Failed => format!(
            "{} checks fail. The release waits until they pass.",
            counted(failed)
        ),
        Standing::Draft => "The pull request is still a draft.".to_owned(),
        Standing::Conflicts => "The pull request has conflicts.".to_owned(),
        Standing::Mismatch => state
            .mismatch()
            .map_or_else(String::new, |(file, written)| {
                format!("{file} says {written}, not {version}.")
            }),
        Standing::NoPull => String::new(),
    };
    let ready = if state.standing() == Standing::Ready {
        "ready"
    } else {
        "not ready yet"
    };
    (format!("{version} is {ready}"), sub)
}

fn ready_words(title: &str, fixes: usize, since: Option<String>) -> String {
    let title = title.trim_end_matches('.');
    let Some(since) = since else {
        return format!("{title}, the first release");
    };
    match fixes {
        0 => format!("{title}, since {since}"),
        1 => format!("{title}, and 1 smaller fix since {since}"),
        n => format!("{title}, and {n} smaller fixes since {since}"),
    }
}

/// The big line and the small one while a run is shown.
pub fn run_headline(run: &Run, active: bool, now_ms: i64) -> (String, String) {
    let version = &run.version;
    if let Some(failure) = &run.failed {
        let words = format!("{} {}", failure.message, run.so_far());
        return (format!("{version} stopped"), words);
    }
    let Some(step) = run.next() else {
        let at = run.finished_at.and_then(|at| i64::try_from(at).ok());
        let when = at.map_or_else(|| "earlier".to_owned(), |at| ago(at, now_ms));
        let checked = match &run.verdict {
            Some(Verdict::Same { .. }) => "The public download was checked.".to_owned(),
            Some(Verdict::Nothing { why }) => format!("Nothing to compare. {why}"),
            None => String::new(),
        };
        let branch = run.branch_note.clone().unwrap_or_default();
        let words = format!("Published {when}. {checked} {branch}");
        return (format!("{version} is live"), words.trim().to_owned());
    };
    if !active {
        let words = format!("Dawsha stopped during this release. {}", run.so_far());
        return (format!("{version} stopped"), words);
    }
    let words = match step {
        Step::Merge => "Merging the pull request",
        Step::Tag => "Tagging the release",
        Step::Publish if run.wait_until.is_some() => "Waiting for the release workflow",
        Step::Publish => "Publishing",
        Step::Check => "Downloading the file to compare it",
        Step::Branch => "Deleting the branch",
    };
    (format!("Releasing {version}"), words.to_owned())
}

/// "just now", "3 days ago", "2 weeks ago".
pub fn ago(at_ms: i64, now_ms: i64) -> String {
    let minutes = (now_ms - at_ms).max(0) / 60_000;
    let said = |n: i64, unit: &str| {
        let s = if n == 1 { "" } else { "s" };
        format!("{n} {unit}{s} ago")
    };
    match minutes {
        0..=4 => "just now".to_owned(),
        5..=59 => said(minutes, "minute"),
        60..=1_439 => said(minutes / 60, "hour"),
        1_440..=20_159 => said(minutes / 1_440, "day"),
        20_160..=86_399 => said(minutes / 10_080, "week"),
        _ => said(minutes / 43_200, "month"),
    }
}

/// A host's timestamp as milliseconds.
pub fn stamp_ms(stamp: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(stamp)
        .ok()
        .map(|at| at.with_timezone(&Utc).timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_checks_is_ready_only_after_three_quiet_minutes() {
        let pushed = "2026-01-01T10:00:00Z";
        let at = stamp_ms(pushed).unwrap_or_default();
        assert!(!quiet(pushed, Some(0), at + QUIET_MS));
        assert!(quiet(pushed, None, at + QUIET_MS + 1));
        assert!(!quiet("", Some(at), at + 1_000));
        assert!(quiet("", Some(at), at + QUIET_MS + 1));
        assert!(!quiet("", None, at));
    }

    #[test]
    fn trying_again_sends_the_notes_on_screen() {
        let run = Run {
            notes: "Old words.".into(),
            tagged: true,
            ..Run::default()
        };
        let again = resumed(run, "New words.\n");
        assert_eq!(again.notes, "New words.");
        assert!(again.tagged);
    }
}
