//! The Board's stories and tasks: grouped by stage, each row opening its details in place.

use super::team_board::{act, linked, nothing, section_head};
use crate::app::{App, Msg};
use crate::team_board_ui::{linked_pr_text, work_stage, TeamBoardMsg as Bm, TeamBoardViewModel};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::WorkItem;
use iced::widget::{column, container, row};
use iced::{Element, Length};

const MEASURE: f32 = 560.0;
const STAGES: [&str; 3] = ["In progress", "To do", "Resolved, waiting to close"];

fn paragraphs(
    mut into: iced::widget::Column<'static, Msg>,
    text: &str,
    look: &Look,
) -> iced::widget::Column<'static, Msg> {
    for paragraph in text.split("\n\n").filter(|part| !part.trim().is_empty()) {
        into = into.push(
            container(ui::tc(look, Role::Body, Ink::Text2, paragraph.to_string()))
                .max_width(MEASURE),
        );
    }
    into
}

fn item_detail(app: &App, project_id: &str, item: &WorkItem, look: &Look) -> Element<'static, Msg> {
    let full = app
        .team_board
        .detail
        .as_ref()
        .filter(|detail| detail.id == item.id);
    let mut body = column![].spacing(ui::tokens::SP2);
    match full {
        Some(full) => {
            if full.description.trim().is_empty() {
                body = body.push(ui::empty_line(look, "No description."));
            } else {
                body = paragraphs(body, &full.description, look);
            }
            if !full.criteria.trim().is_empty() {
                body = body.push(ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    "Acceptance criteria",
                ));
                body = paragraphs(body, &full.criteria, look);
            }
        }
        None if app.team_board.detail_request.is_some() => {
            body = body.push(ui::skeleton(look, Length::Fill, 14.0));
            body = body.push(ui::skeleton(look, Length::Fixed(280.0), 14.0));
        }
        None => body = body.push(ui::empty_line(look, "The details didn't load.")),
    }
    if full.is_some() && !item.pull_requests.is_empty() {
        body = body.push(ui::line(look, Role::Secondary, Ink::Text3, "Pull requests"));
        let mut links = row![]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center);
        for id in &item.pull_requests {
            links = links.push(
                match linked(app, project_id, |p| &p.prs, |pull| pull.id == *id) {
                    Some(pull) => Element::from(
                        ui::btn(look, Kind::Ghost, format!("PR #{id} {}", pull.title)).on_press(
                            act(Bm::OpenPullRequest {
                                project_id: project_id.to_string(),
                                id: *id,
                            }),
                        ),
                    ),
                    None => ui::line(look, Role::Body, Ink::Text3, format!("PR #{id}")).into(),
                },
            );
        }
        body = body.push(links.wrap());
    }
    let mut actions = row![
        ui::btn(look, Kind::Primary, "Start a session on this").on_press(act(Bm::StartItem {
            project_id: project_id.to_string(),
            id: item.id,
        }))
    ]
    .spacing(ui::tokens::SP2);
    let url = full
        .and_then(|full| full.url.clone())
        .or_else(|| item.url.clone());
    if let Some(url) = url.filter(|url| url.starts_with("https://")) {
        actions = actions
            .push(ui::btn(look, Kind::Ghost, "Open in browser").on_press(act(Bm::OpenUrl(url))));
    }
    ui::board_detail(look, body.push(actions))
}

fn item_row(
    app: &App,
    project_id: &str,
    project: &str,
    item: &WorkItem,
    look: &Look,
) -> Element<'static, Msg> {
    let who = if item.mine == Some(true) {
        "You".to_string()
    } else {
        item.assigned_to
            .clone()
            .unwrap_or_else(|| "Nobody yet".into())
    };
    let mut meta = vec![
        format!(
            "{} #{}",
            item.item_type.as_deref().unwrap_or("Work item"),
            item.id
        ),
        who,
        project.to_string(),
    ];
    meta.extend(
        item.iteration
            .as_deref()
            .and_then(|path| path.rsplit('\\').next())
            .filter(|sprint| !sprint.is_empty())
            .map(str::to_string),
    );
    let name = item.assigned_to.as_deref().unwrap_or("?");
    let open = app
        .team_board
        .expanded
        .as_ref()
        .is_some_and(|(at, id)| at == project_id && *id == item.id);
    let prs: Vec<String> = item
        .pull_requests
        .iter()
        .map(|id| {
            let pull = linked(app, project_id, |p| &p.prs, |pull| pull.id == *id);
            linked_pr_text(*id, pull)
        })
        .collect();
    if !prs.is_empty() {
        meta.push(prs.join(", "));
    }
    let head = ui::board_row(
        look,
        ui::BoardRow {
            name: name.to_string(),
            title: item.title.clone(),
            meta: crate::team_board_ui::detail_line(&meta),
            side: item.state.clone(),
            failed: false,
            unread: 0,
            selected: open,
            open,
        },
        act(Bm::Lookup {
            project_id: project_id.to_string(),
            id: item.id,
        }),
    );
    if open {
        column![head, item_detail(app, project_id, item, look)].into()
    } else {
        head
    }
}

pub(super) fn item_sections(
    app: &App,
    model: &TeamBoardViewModel,
    look: &Look,
) -> Element<'static, Msg> {
    let total = app
        .team_board
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .map(|project| project.items.len())
        .sum();
    if model.items.is_empty() {
        return nothing(total, "Nothing is open here.", look);
    }
    let mut out = column![].spacing(ui::tokens::SP5);
    for stage in STAGES {
        let rows: Vec<_> = model
            .items
            .iter()
            .filter(|(_, _, item)| work_stage(&item.state) == stage)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let mut section =
            column![section_head(app, stage, rows.len(), look)].spacing(ui::tokens::SP_H);
        if !app.team_board.collapsed.contains(stage) {
            for (project_id, project, item) in rows {
                section = section.push(item_row(app, project_id, project, item, look));
            }
        }
        out = out.push(section);
    }
    out.into()
}
