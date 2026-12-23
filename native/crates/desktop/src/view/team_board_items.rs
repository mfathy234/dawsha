//! The Board's stories and tasks: grouped by stage, each row opening its details in place.

use super::team_board::{act, linked, nothing, section_head};
use super::team_board_pulls::{is_github, work_mark};
use crate::app::{App, Msg};
use crate::team_board_rows::{current_row, STAGES};
use crate::team_board_text::{first_name, linked_pr_text, work_short_label};
use crate::team_board_ui::{row_order, work_stage, RowKey, TeamBoardMsg as Bm, TeamBoardViewModel};
use crate::ui::{self, Ink, Kind, Look, MetaPart, Role};
use dawsha_devops::model::WorkItem;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

const MEASURE: f32 = 560.0;
const START: &str = "Start a session";
/// The most of a pull request's title its link shows, so it stays inside a narrow row.
const LINK_CHARS: usize = 44;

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
                        ui::btn(
                            look,
                            Kind::Ghost,
                            format!("PR #{id} {}", ui::fit_text(&pull.title, LINK_CHARS)),
                        )
                        .on_press(act(Bm::OpenPullRequest {
                            project_id: project_id.to_string(),
                            id: *id,
                        })),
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

/// The facts on a story or task's second line.
fn facts(app: &App, project_id: &str, project: &str, item: &WorkItem) -> Vec<MetaPart> {
    let who = if item.mine == Some(true) {
        "You".to_string()
    } else {
        let first = first_name(item.assigned_to.as_deref().unwrap_or_default());
        if first.is_empty() {
            "Nobody yet".to_string()
        } else {
            first
        }
    };
    let kind = item.item_type.as_deref();
    let mut parts = vec![
        MetaPart::Work(work_mark(kind), work_short_label(kind, item.id)),
        MetaPart::Text(who),
        MetaPart::Text(project.to_string()),
    ];
    let sprint = item
        .iteration
        .as_deref()
        .and_then(|path| path.rsplit('\\').next())
        .filter(|sprint| !sprint.is_empty());
    parts.extend(sprint.map(|sprint| MetaPart::Text(sprint.to_string())));
    let prs: Vec<String> = item
        .pull_requests
        .iter()
        .map(|id| {
            let pull = linked(app, project_id, |p| &p.prs, |pull| pull.id == *id);
            linked_pr_text(*id, pull)
        })
        .collect();
    if !prs.is_empty() {
        parts.push(MetaPart::Provider {
            github: is_github(app, project_id),
        });
        parts.push(MetaPart::Text(prs.join(", ")));
    } else if work_stage(&item.state) != "To do" {
        parts.push(MetaPart::Text("no pull request yet".to_string()));
    }
    parts
}

/// The state, and before it "Start a session" while the row is pointed at or chosen. The button's place is always
/// kept, so showing it does not move the row.
fn aside(
    app: &App,
    key: &RowKey,
    item: &WorkItem,
    (shown, focused): (bool, bool),
    look: &Look,
) -> Element<'static, Msg> {
    let width = ui::text_width(START, Role::Label, None).ceil() + 2.0 * ui::tokens::SP3 + 6.0;
    let start: Element<'static, Msg> = if shown {
        let button = ui::btn(look, Kind::Ghost, START)
            .size(ui::Size::Sm)
            .on_press(act(Bm::StartItem {
                project_id: key.project.clone(),
                id: key.id,
            }));
        ui::focus_ring(
            look,
            focused && app.team_board.start_focus,
            ui::tokens::R_PILL,
            ui::tip_on(look, button, format!("Start a session on {}", item.title)),
        )
    } else {
        Space::new().into()
    };
    let ink = if work_stage(&item.state) == "In progress" {
        Ink::Accent
    } else {
        Ink::Text3
    };
    let height = Length::Fixed(ui::tokens::H_LG);
    let content = row![
        container(start)
            .width(Length::Fixed(width))
            .height(height)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Center),
        container(ui::line(look, Role::Secondary, ink, item.state.clone()))
            .height(height)
            .align_y(iced::alignment::Vertical::Center),
    ]
    .spacing(ui::tokens::SP2);
    container(content)
        .padding(Padding {
            top: ui::tokens::SP2 - 1.0,
            right: ui::tokens::SP3,
            ..Padding::ZERO
        })
        .into()
}

fn item_row(
    app: &App,
    project_id: &str,
    project: &str,
    item: &WorkItem,
    current: Option<&RowKey>,
    look: &Look,
) -> Element<'static, Msg> {
    let key = RowKey::item(project_id, item.id);
    let open = app
        .team_board
        .expanded
        .as_ref()
        .is_some_and(|(at, id)| at == project_id && *id == item.id);
    let selected = current == Some(&key);
    let hovered = app.team_board.hovered.as_ref() == Some(&key);
    let face = ui::board_face(
        look,
        ui::BoardRow {
            name: item.assigned_to.clone().unwrap_or_else(|| "?".into()),
            title: item.title.clone(),
            unread: 0,
            side: None,
            meta: facts(app, project_id, project, item),
            tip: String::new(),
        },
    );
    let element = ui::board_item(
        look,
        ui::BoardItem {
            face,
            aside: aside(app, &key, item, (selected || hovered, selected), look),
            detail: open.then(|| item_detail(app, project_id, item, look)),
            selected: selected && !open,
            hovered,
            press: act(Bm::Lookup {
                project_id: project_id.to_string(),
                id: item.id,
            }),
            enter: act(Bm::HoverRow(key.clone())),
            exit: act(Bm::LeaveRow(key.clone())),
        },
    );
    container(element)
        .id(key.id_of())
        .width(Length::Fill)
        .into()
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
        .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
        .map(|project| project.items.len())
        .sum();
    if model.items.is_empty() {
        let empty = (
            ui::icons::NAV_WORK,
            "No open stories or tasks",
            "Work assigned to you appears here.",
        );
        return nothing(app, total, empty, look);
    }
    let current = current_row(&app.team_board, &row_order(&app.team_board, model));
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
        let mut section = column![section_head(app, stage, rows.len(), None, look)];
        if !app.team_board.collapsed.contains(stage) {
            let mut list = column![].spacing(ui::tokens::SP_H);
            for (project_id, project, item) in rows {
                list = list.push(item_row(
                    app,
                    project_id,
                    project,
                    item,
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
