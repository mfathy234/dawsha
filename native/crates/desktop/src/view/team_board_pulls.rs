//! The Board's pull requests: three lanes of two-line rows.

use super::team_board::{act, coming, linked, nothing, project_of, section_head, unread};
use crate::app::{App, Msg};
use crate::delivery_detail::review_sentence;
use crate::team_board_rows::{current_row, lane_of, CHECKING, LANES};
use crate::team_board_text::{
    board_build, first_name, review_requested_of_me, reviewer_brief, work_short_label,
};
use crate::team_board_ui::{pr_lane, row_order, RowKey, TeamBoardMsg as Bm, TeamBoardViewModel};
use crate::ui::{self, Look, MetaPart, SideTone, WorkMark};
use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest};
use iced::widget::{column, container};
use iced::{Element, Length};

/// The colour of a story or task's square.
pub(super) fn work_mark(kind: Option<&str>) -> WorkMark {
    let kind = kind.unwrap_or_default().to_lowercase();
    if kind.contains("bug") {
        WorkMark::Bug
    } else if kind.contains("task") {
        WorkMark::Task
    } else if kind.contains("story") || kind.contains("issue") {
        WorkMark::Story
    } else {
        WorkMark::Other
    }
}

pub(super) fn is_github(app: &App, project_id: &str) -> bool {
    project_of(app, project_id).is_some_and(|project| project.provider == ProviderKind::Github)
}

/// The facts on a pull request's second line.
fn facts(app: &App, project_id: &str, project: &str, pull: &PullRequest) -> Vec<MetaPart> {
    let author = if pull.is_mine {
        "You".to_string()
    } else {
        first_name(&pull.author)
    };
    let mut parts = vec![
        MetaPart::Provider {
            github: is_github(app, project_id),
        },
        MetaPart::Text(format!("#{}", pull.id)),
        MetaPart::Text(author),
        MetaPart::Text(project.to_string()),
    ];
    if pr_lane(pull) == Some("Needs you") && review_requested_of_me(pull) {
        parts.push(MetaPart::Chip("Your review".to_string()));
    }
    parts.extend(
        reviewer_brief(&pull.reviewers)
            .into_iter()
            .map(MetaPart::Text),
    );
    for id in &pull.work_items {
        let item = linked(app, project_id, |p| &p.items, |item| item.id == *id);
        let kind = item.and_then(|item| item.item_type.as_deref());
        parts.push(MetaPart::Work(work_mark(kind), work_short_label(kind, *id)));
    }
    parts
}

fn pr_row(
    app: &App,
    project_id: &str,
    project: &str,
    pull: &PullRequest,
    current: Option<&RowKey>,
    look: &Look,
) -> Element<'static, Msg> {
    let key = RowKey::pull(project_id, pull.id);
    let tone = match pull.pipeline {
        PipelineStatus::Passed => SideTone::Good,
        PipelineStatus::Failed => SideTone::Bad,
        PipelineStatus::Running => SideTone::Waiting,
        PipelineStatus::Unknown => SideTone::Quiet,
    };
    let data = ui::BoardRow {
        name: pull.author.clone(),
        title: pull.title.clone(),
        unread: pull.unread_since_mine,
        side: Some((board_build(pull.pipeline).to_string(), tone)),
        meta: facts(app, project_id, project, pull),
        tip: if pull.reviewers.is_empty() {
            String::new()
        } else {
            review_sentence(&pull.reviewers)
        },
    };
    let press = act(Bm::OpenPullRequest {
        project_id: project_id.to_string(),
        id: pull.id,
    });
    let selected = current == Some(&key);
    container(ui::board_row(look, data, selected, press))
        .id(key.id_of())
        .width(Length::Fill)
        .into()
}

pub(super) fn pull_sections(
    app: &App,
    model: &TeamBoardViewModel,
    look: &Look,
) -> Element<'static, Msg> {
    let total = app
        .team_board
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
        .map(|project| project.prs.len())
        .sum();
    if model.prs.is_empty() {
        let empty = (
            ui::icons::BRANCH,
            "No open pull requests",
            "The ones you wrote and the ones waiting for your review appear here.",
        );
        return nothing(app, total, empty, look);
    }
    let current = current_row(&app.team_board, &row_order(&app.team_board, model));
    let mut out = column![].spacing(ui::tokens::SP5);
    let held = model
        .prs
        .iter()
        .any(|(id, _, pull)| lane_of(&app.team_board, id, pull) == Some(CHECKING));
    let checking = held.then_some((CHECKING, ""));
    for (lane, empty) in LANES.into_iter().chain(checking) {
        let rows: Vec<_> = model
            .prs
            .iter()
            .filter(|(id, _, pull)| lane_of(&app.team_board, id, pull) == Some(lane))
            .collect();
        let empty = (!unread(app) && coming(app).is_none()).then_some(empty);
        let mut section = column![section_head(app, lane, rows.len(), empty, look)];
        if !app.team_board.collapsed.contains(lane) && !rows.is_empty() {
            let mut list = column![].spacing(ui::tokens::SP_H);
            for (project_id, project, pull) in rows {
                list = list.push(pr_row(
                    app,
                    project_id,
                    project,
                    pull,
                    current.as_ref(),
                    look,
                ));
            }
            section = section.push(list).spacing(ui::tokens::SP2);
        }
        out = out.push(section);
    }
    out.into()
}
