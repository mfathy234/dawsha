//! The Board's one filter row: the search, the switch of the open tab, the filter pills and "Clear all".

use super::team_board::act;
use crate::app::{App, Msg};
use crate::team_board_text::review_requested_of_me;
use crate::team_board_ui::{BoardTab, Pill, PrShow, TeamBoardMsg as Bm, SEARCH_ID};
use crate::ui::{self, Lead, Look, Role};
use dawsha_devops::model::{BoardScope, PullRequest, WorkItem};
use iced::widget::{column, container, row};
use iced::{Element, Length};

const SEARCH_BASIS: f32 = 260.0;
const SEARCH_MAX: f32 = 420.0;
const MENU_HEIGHT: f32 = 320.0;
const MENU_ID: &str = "board-filter-menu";
/// The room a menu row needs beside its words: its padding and the check.
const MENU_ROOM: f32 = 56.0;
const MENU_WIDEST: f32 = 420.0;
const BUILDS: [(&str, &str); 5] = [
    ("", "Any"),
    ("passed", "Passed"),
    ("failed", "Failed"),
    ("running", "Running"),
    ("unknown", "No build"),
];

type Item = (Option<Element<'static, Msg>>, f32);

/// The fixed choices followed by each name once.
fn choices(fixed: &[(&str, &str)], names: impl Iterator<Item = String>) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = fixed
        .iter()
        .map(|(value, label)| (value.to_string(), label.to_string()))
        .collect();
    let seen: std::collections::BTreeSet<String> = names.filter(|name| !name.is_empty()).collect();
    list.extend(seen.into_iter().map(|name| (name.clone(), name)));
    list
}

/// One filter: what it is called, its choices, the chosen one, its resting value and what a choice sends.
struct Filter {
    pill: Pill,
    label: &'static str,
    list: Vec<(String, String)>,
    value: String,
    rest: &'static str,
    change: fn(String) -> Bm,
}

/// The open menu's choices, the chosen value and what a choice sends.
#[allow(clippy::type_complexity)]
pub(crate) fn open_filter(app: &App) -> Option<(Vec<(String, String)>, String, fn(String) -> Bm)> {
    let open = app.team_board.open_pill?;
    let filters = if app.team_board.tab == BoardTab::Items {
        item_filters(app).0
    } else {
        pr_filters(app).0
    };
    filters
        .into_iter()
        .find(|filter| filter.pill == open)
        .map(|filter| (filter.list, filter.value, filter.change))
}

/// Scrolls the open menu so the entry `index` shows.
pub(crate) fn show_menu_entry(index: usize) -> iced::Task<Msg> {
    let row = ui::tokens::H_LG + ui::tokens::SP_H;
    let y = (index as f32 * row - (MENU_HEIGHT - row) / 2.0).max(0.0);
    iced::widget::operation::scroll_to(
        iced::widget::Id::new(MENU_ID),
        iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(y),
        },
    )
}

fn menu(look: &Look, filter: &Filter, at: Option<usize>) -> Element<'static, Msg> {
    let widest = filter
        .list
        .iter()
        .map(|(_, label)| ui::text_width(label, Role::Body, None))
        .fold(0.0, f32::max);
    let items = filter
        .list
        .iter()
        .enumerate()
        .map(|(index, (value, label))| {
            ui::menu_item_at(
                look,
                Lead::None,
                ui::fit_width(label, MENU_WIDEST - MENU_ROOM, Role::Body, None),
                (*value == filter.value, at == Some(index)),
                Some(act((filter.change)(value.clone()))),
            )
        })
        .collect();
    ui::scroll_fit_named(
        look,
        MENU_ID,
        ui::menu(look, (widest + MENU_ROOM).clamp(180.0, MENU_WIDEST), items),
        MENU_HEIGHT,
    )
}

fn pill(app: &App, look: &Look, filter: Filter) -> Item {
    let value = filter
        .list
        .iter()
        .find(|(value, _)| *value == filter.value)
        .map_or_else(|| filter.value.clone(), |(_, label)| label.clone());
    let (face, width) = ui::board_pill(
        look,
        ui::Pill {
            label: filter.label,
            value,
            open: act(Bm::TogglePill(filter.pill)),
            reset: (filter.value != filter.rest)
                .then(|| act((filter.change)(filter.rest.to_string()))),
        },
    );
    let open = (app.team_board.open_pill == Some(filter.pill))
        .then(|| menu(look, &filter, app.team_board.menu_at));
    (
        Some(ui::anchored_start(face, open, act(Bm::ClosePill))),
        width,
    )
}

fn shown(app: &App) -> impl Iterator<Item = &crate::team_board_ui::BoardProject> {
    app.team_board
        .data
        .iter()
        .flat_map(|data| &data.projects)
        .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
}

/// The project filter, only while more than one project is shown.
fn project_filter(app: &App) -> Option<Filter> {
    let mut projects: Vec<(String, String)> = shown(app)
        .map(|project| (project.id.clone(), project.name.clone()))
        .collect();
    if projects.len() < 2 {
        return None;
    }
    projects.sort_by_key(|(_, name)| name.to_lowercase());
    let mut list = vec![(String::new(), "All".to_string())];
    list.extend(projects);
    Some(Filter {
        pill: Pill::Project,
        label: "Project",
        list,
        value: app.team_board.project_filter.clone(),
        rest: "",
        change: Bm::ProjectChanged,
    })
}

fn pr_row(app: &App, look: &Look) -> (Element<'static, Msg>, f32, Vec<Filter>, bool) {
    let state = &app.team_board;
    let pulls: Vec<&PullRequest> = shown(app).flat_map(|project| &project.prs).collect();
    let segment = |label, value: PrShow, count| ui::Segment {
        label,
        count,
        on: state.pr_show == value,
        press: act(Bm::PrShowChanged(value)),
    };
    let asked = pulls
        .iter()
        .filter(|pull| review_requested_of_me(pull))
        .count();
    let (switch, width) = ui::board_segments(
        look,
        vec![
            segment("Everything", PrShow::Everything, 0),
            segment("Asked to review", PrShow::AskedToReview, asked),
            segment("Mine", PrShow::Mine, 0),
        ],
    );
    let (filters, set) = pr_filters(app);
    (switch, width, filters, set)
}

fn pr_filters(app: &App) -> (Vec<Filter>, bool) {
    let state = &app.team_board;
    let pulls: Vec<&PullRequest> = shown(app).flat_map(|project| &project.prs).collect();
    let mut filters = vec![Filter {
        pill: Pill::Author,
        label: "Author",
        list: choices(&[("", "Any")], pulls.iter().map(|pull| pull.author.clone())),
        value: state.pr_author.clone(),
        rest: "",
        change: Bm::PrAuthorChanged,
    }];
    filters.extend(project_filter(app));
    filters.push(Filter {
        pill: Pill::Build,
        label: "Build",
        list: choices(&BUILDS, std::iter::empty()),
        value: state.pr_build.clone(),
        rest: "",
        change: Bm::PrBuildChanged,
    });
    let set = !(state.pr_author.is_empty()
        && state.project_filter.is_empty()
        && state.pr_build.is_empty());
    (filters, set)
}

fn item_row(app: &App, look: &Look) -> (Element<'static, Msg>, f32, Vec<Filter>, bool) {
    let state = &app.team_board;
    let segment = |label, value: BoardScope| ui::Segment {
        label,
        count: 0,
        on: state.scope == value,
        press: act(Bm::ScopeChanged(value)),
    };
    let (switch, width) = ui::board_segments(
        look,
        vec![
            segment("Current sprint", BoardScope::Sprint),
            segment("All open", BoardScope::Open),
        ],
    );
    let (filters, set) = item_filters(app);
    (switch, width, filters, set)
}

fn item_filters(app: &App) -> (Vec<Filter>, bool) {
    let state = &app.team_board;
    let items: Vec<&WorkItem> = shown(app).flat_map(|project| &project.items).collect();
    let mut filters = vec![
        Filter {
            pill: Pill::Assignee,
            label: "Assigned to",
            list: choices(
                &[
                    ("me", "Me"),
                    ("everyone", "Everyone"),
                    ("unassigned", "Nobody yet"),
                ],
                items.iter().filter_map(|item| item.assigned_to.clone()),
            ),
            value: state.item_person.clone(),
            rest: "me",
            change: Bm::ItemPersonChanged,
        },
        Filter {
            pill: Pill::Type,
            label: "Type",
            list: choices(
                &[("", "Any")],
                items.iter().filter_map(|item| item.item_type.clone()),
            ),
            value: state.item_type.clone(),
            rest: "",
            change: Bm::ItemTypeChanged,
        },
    ];
    filters.extend(project_filter(app));
    let set = state.item_person != "me"
        || !state.item_type.is_empty()
        || !state.project_filter.is_empty();
    (filters, set)
}

/// Splits the items into lines as a wrapping row does: the next one starts a line when it no longer fits.
fn lines(items: Vec<Item>, width: f32) -> Vec<(Vec<Item>, f32)> {
    let mut out: Vec<(Vec<Item>, f32)> = Vec::new();
    for item in items {
        match out.last_mut() {
            Some((line, used)) if *used + ui::tokens::SP3 + item.1 <= width => {
                *used += ui::tokens::SP3 + item.1;
                line.push(item);
            }
            _ => {
                let used = item.1;
                out.push((vec![item], used));
            }
        }
    }
    out
}

fn search(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let hint = if app.team_board.tab == BoardTab::Items {
        "Search by title, number or person"
    } else {
        "Search by title, number, person or branch"
    };
    let field = ui::board_search(look, SEARCH_ID, hint, &app.team_board.query, |query| {
        act(Bm::QueryChanged(query))
    });
    // Escape empties a search before it leaves the field.
    let clear = (!app.team_board.query.is_empty()).then(|| act(Bm::QueryChanged(String::new())));
    container(ui::watch::on_escape_maybe(field, clear))
        .width(Length::Fixed(width))
        .height(Length::Fixed(ui::SEARCH_HEIGHT))
        .into()
}

/// The filter row for a page `width` wide.
pub(super) fn toolbar(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let (switch, switch_width, filters, set) = if app.team_board.tab == BoardTab::Items {
        item_row(app, look)
    } else {
        pr_row(app, look)
    };
    let (mark, mark_width) = ui::board_separator(look);
    let mut items: Vec<Item> = vec![
        (None, SEARCH_BASIS.min(width)),
        (Some(switch), switch_width),
        (Some(mark), mark_width),
    ];
    items.extend(filters.into_iter().map(|filter| pill(app, look, filter)));
    if set {
        let (clear, clear_width) = ui::board_clear(look, act(Bm::ClearPills));
        items.push((Some(clear), clear_width));
    }
    let mut out = column![].spacing(ui::tokens::SP2);
    for (line, used) in lines(items, width) {
        let mut bar = row![]
            .spacing(ui::tokens::SP3)
            .height(Length::Fixed(ui::SEARCH_HEIGHT))
            .align_y(iced::Alignment::Center);
        for (element, basis) in line {
            bar = bar.push(element.unwrap_or_else(|| {
                let spare = (width - used).max(0.0);
                search(app, look, (basis + spare).min(SEARCH_MAX).min(width))
            }));
        }
        out = out.push(bar);
    }
    out.into()
}
