//! The Board's toolbar: the search, the choices for the open tab and the project picker.

use super::team_board::act;
use crate::app::{App, Msg};
use crate::team_board_ui::{BoardTab, PrShow, TeamBoardMsg as Bm};
use crate::ui::{self, Choice, Look};
use dawsha_devops::model::BoardScope;
use iced::widget::{column, container, row};
use iced::{Element, Length};

const SEARCH_WIDTH: f32 = 420.0;
/// In a narrower window the search takes its own line when there is a project picker too, as the filters need the room.
const ONE_LINE: f32 = 1100.0;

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
        |id| act(Bm::ProjectChanged(id)),
    ))
}

fn pr_filters(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let state = &app.team_board;
    let segment = |label: &'static str, value: PrShow| {
        (label, state.pr_show == value, act(Bm::PrShowChanged(value)))
    };
    let authors = state
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .flat_map(|project| &project.prs)
        .map(|pull| pull.author.clone());
    vec![
        ui::flat_choices(
            look,
            ui::tokens::H_MD,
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
        (label, state.scope == value, act(Bm::ScopeChanged(value)))
    };
    vec![
        ui::flat_choices(
            look,
            ui::tokens::H_MD,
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
            |person| act(Bm::ItemPersonChanged(person)),
        ),
        ui::picker(
            look,
            choices(
                &[("", "Every type")],
                items().filter_map(|item| item.item_type.clone()),
            ),
            &state.item_type,
            |kind| act(Bm::ItemTypeChanged(kind)),
        ),
    ]
}

pub(super) fn toolbar(app: &App, look: &Look) -> Element<'static, Msg> {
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
    let project = project_picker(app, look);
    let below = app.window.width < ONE_LINE && project.is_some();
    let mut controls = row![]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    for filter in filters.into_iter().chain(project) {
        controls = controls.push(filter);
    }
    let search = container(search)
        .width(Length::Fill)
        .max_width(SEARCH_WIDTH);
    if below {
        column![search, controls].spacing(ui::tokens::SP2).into()
    } else {
        row![search, controls]
            .spacing(ui::tokens::SP4)
            .align_y(iced::Alignment::Center)
            .into()
    }
}
