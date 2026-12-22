//! The Board: every project's pull requests in three lanes and its stories and tasks by stage, with their filters.

use super::team_board_filters::toolbar;
use super::team_board_items;
use crate::app::{App, Msg};
use crate::delivery_detail::review_sentence;
use crate::delivery_ui::pipeline_text;
use crate::team_board_ui::{
    linked_item_label, pr_lane, view_model, BoardProject, BoardTab, TeamBoardMsg as Bm,
    TeamBoardViewModel,
};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

const BOARD_WIDTH: f32 = 1080.0;
const LANES: [(&str, &str); 3] = [
    ("Needs you", "Nothing needs you right now."),
    ("Waiting on others", "Nobody owes you an answer."),
    ("Ready to merge", "Nothing is ready to merge yet."),
];

pub(super) fn act(message: Bm) -> Msg {
    Msg::TeamBoard(message)
}

fn header(app: &App, model: &TeamBoardViewModel, look: &Look) -> Element<'static, Msg> {
    let read = app.team_board.data.is_some();
    let tab = |label, count: usize, tab: BoardTab| {
        (
            label,
            read.then_some(count),
            app.team_board.tab == tab,
            act(Bm::TabChanged(tab)),
        )
    };
    let tabs = ui::board_tabs(
        look,
        vec![
            tab("Pull requests", model.prs.len(), BoardTab::PullRequests),
            tab("Stories and tasks", model.items.len(), BoardTab::Items),
        ],
    );
    let loading = app.team_board.loading;
    let bar = row![
        ui::line(look, Role::SectionTitle, Ink::Text, "Board"),
        tabs,
        Space::new().width(Length::Fill),
        ui::btn(
            look,
            Kind::Ghost,
            if loading { "Refreshing…" } else { "Refresh" }
        )
        .on_press_maybe((!loading).then(|| act(Bm::Refresh))),
    ]
    .spacing(ui::tokens::SP4)
    .height(Length::Fixed(ui::BOARD_HEAD))
    .align_y(iced::Alignment::Center);
    container(bar)
        .padding(Padding::from([0.0, ui::tokens::SP6]))
        .into()
}

/// What could not be read, next to whatever was.
fn notices(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let mut failed: Vec<String> = app.team_board.error.iter().cloned().collect();
    let mut notes = Vec::new();
    if let Some(data) = app.team_board.data.as_ref() {
        failed.extend(data.error.clone());
        failed.extend(data.projects.iter().filter_map(|project| {
            let error = project.error.as_ref()?;
            Some(format!("{}: {error}", project.name))
        }));
        notes.extend(data.note.clone());
    }
    let mut out: Vec<Element<'static, Msg>> = Vec::new();
    if !failed.is_empty() {
        let accounts = ui::btn(look, Kind::Ghost, "Connected accounts")
            .size(ui::Size::Sm)
            .on_press(Msg::OpenConnectedAccounts);
        out.push(
            row![
                ui::t(look, Role::Secondary, failed.join(" ")).width(Length::Fill),
                accounts
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
            .into(),
        );
    }
    for note in notes {
        out.push(ui::callout(look, ui::Severity::Info, note, None));
    }
    out
}

pub(super) fn section_head(
    app: &App,
    title: &'static str,
    count: usize,
    look: &Look,
) -> Element<'static, Msg> {
    let open = !app.team_board.collapsed.contains(title);
    ui::fold_head(look, title, count, open, act(Bm::ToggleSection(title)))
}

/// The pull request or story `id` of a project, when it is on the Board.
pub(super) fn linked<'a, T>(
    app: &'a App,
    project_id: &str,
    list: impl Fn(&'a BoardProject) -> &'a [T],
    found: impl Fn(&T) -> bool,
) -> Option<&'a T> {
    let data = app.team_board.data.as_ref()?;
    let project = data
        .projects
        .iter()
        .find(|project| project.id == project_id)?;
    list(project).iter().find(|item| found(item))
}

fn provider_of(app: &App, project_id: &str) -> &'static str {
    let provider = app
        .team_board
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .find(|project| project.id == project_id)
        .map(|project| project.provider);
    if provider == Some(ProviderKind::Azure) {
        "Azure DevOps"
    } else {
        "GitHub"
    }
}

fn pr_row(
    app: &App,
    project_id: &str,
    project: &str,
    pull: &PullRequest,
    look: &Look,
) -> Element<'static, Msg> {
    let author = if pull.is_mine { "You" } else { &pull.author };
    let mut meta = vec![
        format!("#{}", pull.id),
        author.to_string(),
        project.to_string(),
        provider_of(app, project_id).to_string(),
    ];
    if !pull.reviewers.is_empty() {
        meta.push(review_sentence(&pull.reviewers));
    }
    let links: Vec<String> = pull
        .work_items
        .iter()
        .map(|id| {
            let item = linked(app, project_id, |p| &p.items, |item| item.id == *id);
            linked_item_label(*id, item)
        })
        .collect();
    if !links.is_empty() {
        meta.push(links.join(", "));
    }
    ui::board_row(
        look,
        ui::BoardRow {
            name: pull.author.clone(),
            title: pull.title.clone(),
            meta: crate::team_board_ui::detail_line(&meta),
            side: pipeline_text(pull.pipeline).to_string(),
            failed: pull.pipeline == PipelineStatus::Failed,
            unread: pull.unread_since_mine,
            selected: false,
            open: false,
        },
        act(Bm::OpenPullRequest {
            project_id: project_id.to_string(),
            id: pull.id,
        }),
    )
}

/// A sentence where rows would be.
fn quiet(look: &Look, words: &'static str) -> Element<'static, Msg> {
    container(ui::line(look, Role::Body, Ink::Text3, words))
        .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP3]))
        .into()
}

pub(super) fn nothing(total: usize, empty: &'static str, look: &Look) -> Element<'static, Msg> {
    if total == 0 {
        return quiet(look, empty);
    }
    column![
        quiet(look, "Nothing matches these filters."),
        ui::btn(look, Kind::Default, "Clear filters").on_press(act(Bm::ClearFilters)),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn pull_sections(app: &App, model: &TeamBoardViewModel, look: &Look) -> Element<'static, Msg> {
    let total = app
        .team_board
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .map(|project| project.prs.len())
        .sum();
    if model.prs.is_empty() {
        return nothing(total, "You have no open pull requests.", look);
    }
    let mut out = column![].spacing(ui::tokens::SP5);
    for (lane, empty) in LANES {
        let rows: Vec<_> = model
            .prs
            .iter()
            .filter(|(_, _, pull)| pr_lane(pull) == Some(lane))
            .collect();
        let mut section =
            column![section_head(app, lane, rows.len(), look)].spacing(ui::tokens::SP_H);
        if !app.team_board.collapsed.contains(lane) {
            if rows.is_empty() {
                section = section.push(quiet(look, empty));
            }
            for (project_id, project, pull) in rows {
                section = section.push(pr_row(app, project_id, project, pull, look));
            }
        }
        out = out.push(section);
    }
    out.into()
}

/// Renders the Board from state only; provider and filesystem work runs in `app::team_board`.
pub fn view(app: &App, palette: Palette) -> Element<'_, Msg> {
    let look = Look::new(palette);
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    let mut content = column![toolbar(app, &look)].spacing(ui::tokens::SP3);
    for notice in notices(app, &look) {
        content = content.push(notice);
    }
    content = content.push(if app.team_board.data.is_none() && app.team_board.loading {
        let mut bars = column![].spacing(ui::tokens::SP_H);
        for _ in 0..4 {
            bars = bars.push(ui::board_skeleton(&look));
        }
        bars.into()
    } else if app.team_board.data.is_none() {
        Space::new().height(Length::Shrink).into()
    } else if app.team_board.tab == BoardTab::Items {
        team_board_items::item_sections(app, &model, &look)
    } else {
        pull_sections(app, &model, &look)
    });
    let body = container(content).max_width(BOARD_WIDTH).padding(Padding {
        top: ui::tokens::SP3,
        right: ui::tokens::SP6,
        bottom: ui::tokens::SP8,
        left: ui::tokens::SP6,
    });
    let page = column![
        header(app, &model, &look),
        ui::seam(&look),
        ui::scroll(&look, body.width(Length::Fill)),
    ];
    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
