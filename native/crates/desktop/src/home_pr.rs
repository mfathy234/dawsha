//! Home's pull request widget: which open pull request leads, its three steps (checks, review, merge) and the words the card
//! shows. Pure, so the ranking and the steps are tested without a window or a provider.

use dawsha_devops::model::{PipelineStatus, PullRequest, ReviewerVote};
use std::time::{Duration, Instant};

/// How often the pull request read runs while Home shows.
pub const PR_REFRESH_EVERY: Duration = Duration::from_secs(60);

/// Decides when the pull request read may run: the first time Home shows, then at most once every [`PR_REFRESH_EVERY`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PrGate {
    last: Option<Instant>,
}

impl PrGate {
    /// Whether a read is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|at| now.saturating_duration_since(at) >= PR_REFRESH_EVERY)
    }

    /// Records that a read started at `now`.
    pub fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }
}

/// One pull request as the widget lists it: the project it belongs to and the pull request itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrListed {
    pub project: String,
    pub pr: PullRequest,
}

/// The state of one of the three steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Ok,
    Active,
    Todo,
    Fail,
}

/// The three steps a pull request walks through, as the card draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrSteps {
    pub checks: StepState,
    pub review: StepState,
    pub merge: StepState,
}

/// Which pull request leads: a passing one first, then a failing one, a running one and one with no checks reported.
pub fn pipeline_rank(status: PipelineStatus) -> u8 {
    match status {
        PipelineStatus::Passed => 0,
        PipelineStatus::Failed => 1,
        PipelineStatus::Running => 3,
        PipelineStatus::Unknown => 4,
    }
}

/// The pull request the card leads with: the lowest rank, the first one listed among equals.
pub fn pick_pull_request(listed: &[PrListed]) -> Option<&PrListed> {
    listed.iter().reduce(|best, item| {
        if pipeline_rank(item.pr.pipeline) < pipeline_rank(best.pr.pipeline) {
            item
        } else {
            best
        }
    })
}

/// The checks sentence under the title.
pub fn checks_text(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Passed => "Checks passed",
        PipelineStatus::Failed => "Checks failed",
        PipelineStatus::Running => "Checks running",
        PipelineStatus::Unknown => "No checks reported",
    }
}

/// Whether the reviewers approved: at least one approval and no request for changes.
pub fn approved(pr: &PullRequest) -> bool {
    let approves = pr
        .reviewers
        .iter()
        .any(|reviewer| reviewer.vote == ReviewerVote::Approve);
    let asks_changes = pr
        .reviewers
        .iter()
        .any(|reviewer| reviewer.vote == ReviewerVote::RequestChanges);
    approves && !asks_changes
}

/// The three steps: checks from the pipeline; review once checks are through; merge once review is done or none is asked.
pub fn pr_steps(pr: &PullRequest) -> PrSteps {
    let checks = match pr.pipeline {
        PipelineStatus::Failed => StepState::Fail,
        PipelineStatus::Running => StepState::Active,
        PipelineStatus::Passed => StepState::Ok,
        PipelineStatus::Unknown => StepState::Todo,
    };
    let is_approved = approved(pr);
    let review = if checks != StepState::Ok {
        StepState::Todo
    } else if is_approved {
        StepState::Ok
    } else {
        StepState::Active
    };
    let merge = if checks == StepState::Ok && (is_approved || pr.reviewers.is_empty()) {
        StepState::Active
    } else {
        StepState::Todo
    };
    PrSteps {
        checks,
        review,
        merge,
    }
}

/// The card's subtitle: the project and the checks sentence, such as "Project · Checks passed".
pub fn subtitle(listed: &PrListed) -> String {
    format!("{} · {}", listed.project, checks_text(listed.pr.pipeline))
}

/// The number shown on the chip, such as "#42".
pub fn number_text(pr: &PullRequest) -> String {
    format!("#{}", pr.id)
}
