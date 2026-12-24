//! Which rows the Board shows and in what order, for the screen and the keyboard alike.

use crate::team_board_ui::{BoardTab, TeamBoardState, TeamBoardViewModel};
use dawsha_devops::model::PullRequest;

/// The pull request lanes, each with what it says when empty.
pub const LANES: [(&str, &str); 3] = [
    ("Needs you", "Nothing needs you right now."),
    ("Waiting on others", "Nobody owes you an answer."),
    ("Ready to merge", "Nothing is ready to merge yet."),
];
/// The stages of stories and tasks, in order.
pub const STAGES: [&str; 3] = ["In progress", "To do", "Resolved, waiting to close"];

/// One Board row, by what it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RowKey {
    /// A story or task rather than a pull request.
    pub item: bool,
    /// Project that owns it.
    pub project: String,
    /// Its number.
    pub id: u64,
}

impl RowKey {
    /// A pull request's row.
    pub fn pull(project: &str, id: u64) -> Self {
        Self {
            item: false,
            project: project.to_string(),
            id,
        }
    }

    /// The id the row has on the page, to bring it into view.
    pub fn id_of(&self) -> iced::widget::Id {
        iced::widget::Id::from(format!(
            "board-row-{}-{}-{}",
            self.item, self.project, self.id
        ))
    }

    /// A story or task's row.
    pub fn item(project: &str, id: u64) -> Self {
        Self {
            item: true,
            project: project.to_string(),
            id,
        }
    }
}

/// A filter pill with a menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pill {
    Author,
    Project,
    Build,
    Assignee,
    Type,
}

/// The rows on screen, top to bottom, leaving out folded sections.
pub fn row_order(state: &TeamBoardState, model: &TeamBoardViewModel) -> Vec<RowKey> {
    let shown = |title: &&str| !state.collapsed.contains(title);
    if state.tab == BoardTab::Items {
        return STAGES
            .iter()
            .filter(|stage| shown(stage))
            .flat_map(|stage| {
                model
                    .items
                    .iter()
                    .filter(move |(_, _, item)| work_stage(&item.state) == *stage)
                    .map(|(project, _, item)| RowKey::item(project, item.id))
            })
            .collect();
    }
    LANES
        .iter()
        .map(|(lane, _)| *lane)
        .chain([CHECKING])
        .filter(|lane| shown(lane))
        .flat_map(|lane| {
            model
                .prs
                .iter()
                .filter(move |(project, _, pull)| lane_of(state, project, pull) == Some(lane))
                .map(|(project, _, pull)| RowKey::pull(project, pull.id))
        })
        .collect()
}

/// The row the keyboard is on: the chosen one while it is shown, else the first.
pub fn current_row(state: &TeamBoardState, rows: &[RowKey]) -> Option<RowKey> {
    state
        .selected
        .clone()
        .filter(|key| rows.contains(key))
        .or_else(|| rows.first().cloned())
}

/// Where a new card waits until its details say which lane it belongs in.
pub const CHECKING: &str = "Checking";

/// The lane a card is drawn in now.
pub fn lane_of(
    state: &TeamBoardState,
    project_id: &str,
    pull: &PullRequest,
) -> Option<&'static str> {
    if state.unplaced.contains(&(project_id.to_string(), pull.id)) {
        Some(CHECKING)
    } else {
        pr_lane(pull)
    }
}

/// The Dawsha 1 Board's PR lane, or none when the PR is not in its review workflow.
pub fn pr_lane(pull: &PullRequest) -> Option<&'static str> {
    let requested_changes = pull.reviewers.iter().any(|reviewer| {
        !reviewer.is_me && reviewer.vote == dawsha_devops::model::ReviewerVote::RequestChanges
    });
    let needs_reply = pull.unread_since_mine > 0
        && (pull.is_mine || pull.reviewers.iter().any(|reviewer| reviewer.is_me));
    if pull.waiting_on_me
        || (pull.is_mine
            && (pull.pipeline == dawsha_devops::model::PipelineStatus::Failed || requested_changes))
        || needs_reply
    {
        return Some("Needs you");
    }
    if pull.last_comment_by_me
        || pull.reviewers.iter().any(|reviewer| {
            reviewer.is_me && reviewer.vote != dawsha_devops::model::ReviewerVote::Waiting
        })
    {
        return Some("Waiting on others");
    }
    let passing = !matches!(
        pull.pipeline,
        dawsha_devops::model::PipelineStatus::Failed
            | dawsha_devops::model::PipelineStatus::Running
    );
    if pull.is_mine
        && passing
        && !requested_changes
        && pull.reviewers.iter().all(|reviewer| {
            reviewer.is_me || reviewer.vote == dawsha_devops::model::ReviewerVote::Approve
        })
    {
        return Some("Ready to merge");
    }
    None
}

/// The detail line of a Board row. Each part is isolated, so a right-to-left name cannot reorder the line round it.
pub fn detail_line(parts: &[String]) -> String {
    let isolated: Vec<String> = parts
        .iter()
        .map(|part| format!("\u{2068}{part}\u{2069}"))
        .collect();
    isolated.join(" · ")
}

/// The grouped Team Board stage for a provider's work item state.
pub fn work_stage(state: &str) -> &'static str {
    match state.trim().to_ascii_lowercase().as_str() {
        "active" | "in progress" | "doing" | "committed" | "started" => "In progress",
        "resolved" | "in review" | "ready for test" | "testing" | "ready" => {
            "Resolved, waiting to close"
        }
        _ => "To do",
    }
}
