//! The Board: every project's pull requests in three lanes and its stories and tasks by stage, with their filters.

use super::team_board_items;
use crate::app::{App, Msg};
use crate::delivery_detail::review_sentence;
use crate::team_board_ui::{
    pr_lane, view_model, BoardTab, PrShow, TeamBoardMsg as Bm, TeamBoardViewModel,
};
use crate::theme::Palette;
use crate::ui::{self, Choice, Ink, Kind, Look, Role, SegStyle, Tone};
use dawsha_devops::model::{BoardScope, PipelineStatus, ProviderKind, PullRequest};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const BOARD_WIDTH: f32 = 1080.0;
const SEARCH_WIDTH: f32 = 420.0;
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
    let label = |name: &str, count: usize| {
        if read {
            format!("{name} {count}")
        } else {
            name.to_string()
        }
    };
    let tabs = ui::tabs(
        look,
        false,
        vec![
            ui::tab(
                label("Pull requests", model.prs.len()),
                app.team_board.tab == BoardTab::PullRequests,
                act(Bm::TabChanged(BoardTab::PullRequests)),
            ),
            ui::tab(
                label("Stories and tasks", model.items.len()),
                app.team_board.tab == BoardTab::Items,
                act(Bm::TabChanged(BoardTab::Items)),
            ),
        ],
    );
    let loading = app.team_board.loading;
    row![
        ui::line(look, Role::PageTitle, Ink::Text, "Board"),
        tabs,
        Space::new().width(Length::Fill),
        ui::btn(
            look,
            Kind::Ghost,
            if loading { "Refreshing…" } else { "Refresh" }
        )
        .on_press_maybe((!loading).then(|| act(Bm::Refresh))),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center)
    .into()
}

/// "Any …" followed by each value once.
fn choices(first: &[(&str, &str)], values: impl Iterator<Item = String>) -> Vec<Choice> {
    let mut list: Vec<Choice> = first
        .iter()
        .map(|(value, label)| Choice::new(*value, *label))
        .collect();
    let seen: std::collections::BTreeSet<String> = values.collect();
    list.extend(
        seen.into_iter()
            .map(|value| Choice::new(value.clone(), value)),
    );
    list
}

fn project_picker(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let data = app.team_board.data.as_ref()?;
    let shown: Vec<Choice> = data
        .projects
        .iter()
        .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
        .map(|project| Choice::new(project.id.clone(), project.name.clone()))
        .collect();
    if shown.len() < 2 {
        return None;
    }
    let mut list = vec![Choice::new("", "All projects")];
    list.extend(shown);
    Some(ui::picker(
        look,
        list,
        &app.team_board.project_filter,
        150.0,
        |id| act(Bm::ProjectChanged(id)),
    ))
}

fn pr_filters(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let state = &app.team_board;
    let segment = |label: &'static str, value: PrShow| {
        ui::segment(label, state.pr_show == value, act(Bm::PrShowChanged(value)))
    };
    let authors = state
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .flat_map(|project| &project.prs)
        .map(|pull| pull.author.clone());
    vec![
        ui::segmented(
            look,
            SegStyle::Quiet,
            true,
            vec![
                segment("Everything", PrShow::Everything),
                segment("Asked to review", PrShow::AskedToReview),
                segment("Mine", PrShow::Mine),
            ],
        ),
        ui::picker(
            look,
            choices(&[("", "Any author")], authors),
            &state.pr_author,
            150.0,
            |author| act(Bm::PrAuthorChanged(author)),
        ),
    ]
}

fn item_filters(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let state = &app.team_board;
    let items = || {
        state
            .data
            .iter()
            .flat_map(|data| &data.projects)
            .flat_map(|project| &project.items)
    };
    let scope = |label: &'static str, value: BoardScope| {
        ui::segment(label, state.scope == value, act(Bm::ScopeChanged(value)))
    };
    vec![
        ui::segmented(
            look,
            SegStyle::Quiet,
            true,
            vec![
                scope("Current sprint", BoardScope::Sprint),
                scope("All open", BoardScope::Open),
            ],
        ),
        ui::picker(
            look,
            choices(
                &[
                    ("me", "Assigned to me"),
                    ("everyone", "Everyone"),
                    ("unassigned", "Nobody yet"),
                ],
                items().filter_map(|item| item.assigned_to.clone()),
            ),
            &state.item_person,
            160.0,
            |person| act(Bm::ItemPersonChanged(person)),
        ),
        ui::picker(
            look,
            choices(
                &[("", "Every type")],
                items().filter_map(|item| item.item_type.clone()),
            ),
            &state.item_type,
            120.0,
            |kind| act(Bm::ItemTypeChanged(kind)),
        ),
    ]
}

fn toolbar(app: &App, look: &Look) -> Element<'static, Msg> {
    let hint = if app.team_board.tab == BoardTab::Items {
        "Search by title, number or person"
    } else {
        "Search by title, number, person or branch"
    };
    let search = ui::field(look, hint, app.team_board.query.clone())
        .search()
        .compact()
        .on_input(|query| act(Bm::QueryChanged(query)));
    let filters = if app.team_board.tab == BoardTab::Items {
        item_filters(app, look)
    } else {
        pr_filters(app, look)
    };
    let mut bar = row![container(search)
        .width(Length::Fill)
        .max_width(SEARCH_WIDTH)]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    for filter in filters {
        bar = bar.push(filter);
    }
    if let Some(picker) = project_picker(app, look) {
        bar = bar.push(picker);
    }
    bar.into()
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
            .on_press(Msg::ToggleSettings);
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
    ui::list_row(look, title)
        .lead(ui::list::Lead::Icon(if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        }))
        .meta(count.to_string())
        .on_press(act(Bm::ToggleSection(title)))
        .into()
}

fn pipeline(status: PipelineStatus) -> (&'static str, Tone) {
    match status {
        PipelineStatus::Failed => ("Failed", Tone::Error),
        PipelineStatus::Passed => ("Passed", Tone::Done),
        PipelineStatus::Running => ("Running", Tone::Needs),
        PipelineStatus::Unknown => ("No status", Tone::Muted),
    }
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
    let (status, tone) = pipeline(pull.pipeline);
    let mut item = ui::list_row(look, pull.title.clone())
        .lead(ui::list::Lead::Element(ui::avatar(look, &pull.author)))
        .secondary(meta.join(" · "));
    if pull.unread_since_mine > 0 {
        let new = format!("{} new", pull.unread_since_mine);
        item = item.trailing(ui::chip(look, Tone::Needs, new));
    }
    item.trailing(ui::chip(look, tone, status))
        .on_press(act(Bm::OpenPullRequest {
            project_id: project_id.to_string(),
            id: pull.id,
        }))
        .into()
}

pub(super) fn nothing(total: usize, empty: &'static str, look: &Look) -> Element<'static, Msg> {
    if total == 0 {
        return ui::empty_line(look, empty);
    }
    column![
        ui::empty_line(look, "Nothing matches these filters."),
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
    let mut out = column![].spacing(ui::tokens::SP3);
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
                section = section.push(ui::empty_line(look, empty));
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
    let mut content = column![
        header(app, &model, &look),
        ui::seam(&look),
        toolbar(app, &look)
    ]
    .spacing(ui::tokens::SP3)
    .max_width(BOARD_WIDTH);
    for notice in notices(app, &look) {
        content = content.push(notice);
    }
    content = content.push(if app.team_board.data.is_none() && app.team_board.loading {
        let mut bars = column![].spacing(ui::tokens::SP2);
        for _ in 0..4 {
            bars = bars.push(ui::skeleton(&look, Length::Fill, ui::tokens::ROW_TALL));
        }
        bars.into()
    } else if app.team_board.data.is_none() {
        Space::new().height(Length::Shrink).into()
    } else if app.team_board.tab == BoardTab::Items {
        team_board_items::item_sections(app, &model, &look)
    } else {
        pull_sections(app, &model, &look)
    });
    ui::page(&look, container(content).center_x(Length::Fill))
}
