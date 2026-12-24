//! The Board: every project's pull requests in three lanes and its stories and tasks by stage, with their filters.

use super::team_board_filters::toolbar;
use super::team_board_notice::notice;
use super::{team_board_items, team_board_pulls};
use crate::app::{App, Msg};
use crate::team_board_ui::{
    view_model, BoardProject, BoardTab, Pending, TeamBoardMsg as Bm, TeamBoardViewModel, SCROLL_ID,
};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

const BOARD_WIDTH: f32 = 1080.0;
const SKELETON_ROWS: usize = 6;
/// The room of the empty page, which stands in a scrolling column.
const EMPTY_HEIGHT: f32 = 320.0;
/// The widest a session's name stands on the way back to it.
const BACK_NAME: f32 = 140.0;
/// Under this width the way back has no room for the session's name; its tip still says it.
const BACK_NAMED: f32 = 700.0;

pub(super) fn act(message: Bm) -> Msg {
    Msg::TeamBoard(message)
}

fn header(app: &App, model: &TeamBoardViewModel, look: &Look, width: f32) -> Element<'static, Msg> {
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
        back_to_session(app, look, width < BACK_NAMED),
        ui::btn(
            look,
            Kind::Ghost,
            if loading { "Refreshing…" } else { "Refresh" }
        )
        .size(ui::Size::Sm)
        .on_press_maybe((!loading).then(|| act(Bm::Refresh))),
    ]
    .spacing(ui::tokens::SP5)
    .height(Length::Fixed(ui::BOARD_HEAD))
    .align_y(iced::Alignment::Center);
    container(bar)
        .padding(Padding::from([0.0, ui::tokens::SP6]))
        .into()
}

/// The way back to the session the person came from, while there is one.
fn back_to_session(app: &App, look: &Look, short: bool) -> Element<'static, Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Space::new().into();
    };
    let name = ui::fit_width(&pane.name, BACK_NAME, Role::Label, None);
    let words = if short {
        "Back".to_string()
    } else {
        format!("Back to {name}")
    };
    let button = ui::btn(look, Kind::Default, words)
        .icon(ui::icons::CHEVRON_LEFT)
        .size(ui::Size::Sm)
        .on_press(Msg::HomeOpen(app.focused));
    ui::tip_on(look, button, format!("Back to the {} session", pane.name))
}

/// The pull request or story `id` of a project, when it is on the Board.
pub(super) fn linked<'a, T>(
    app: &'a App,
    project_id: &str,
    list: impl Fn(&'a BoardProject) -> &'a [T],
    found: impl Fn(&T) -> bool,
) -> Option<&'a T> {
    let project = project_of(app, project_id)?;
    list(project).iter().find(|item| found(item))
}

pub(super) fn project_of<'a>(app: &'a App, project_id: &str) -> Option<&'a BoardProject> {
    let data = app.team_board.data.as_ref()?;
    data.projects
        .iter()
        .find(|project| project.id == project_id)
}

pub(super) fn section_head<'a>(
    app: &App,
    title: &'static str,
    count: usize,
    empty: Option<&'a str>,
    look: &Look,
) -> Element<'a, Msg> {
    let open = !app.team_board.collapsed.contains(title);
    ui::fold_head(
        look,
        title,
        count,
        open,
        empty,
        act(Bm::ToggleSection(title)),
    )
}

/// Whether some of the Board could not be read, so an empty list proves nothing.
pub(super) fn unread(app: &App) -> bool {
    let state = &app.team_board;
    state.error.is_some()
        || state.data.as_ref().is_some_and(|data| {
            data.error.is_some()
                || data.projects.iter().any(|project| {
                    project.error.is_some()
                        && !app.settings.devops_hidden_project_ids.contains(&project.id)
                })
        })
}

/// What stands in the body when nothing is shown: why, and the way out when filters did it. After a failed read with
/// nothing to show, the notice says it all.
pub(super) fn nothing(
    app: &App,
    total: usize,
    empty: (ui::icons::Icon, &'static str, &'static str),
    look: &Look,
) -> Element<'static, Msg> {
    if total == 0 && unread(app) {
        return Space::new().height(Length::Shrink).into();
    }
    if total == 0 {
        let (icon, title, sentence) = empty;
        return container(ui::empty_page(look, icon, title, sentence, Vec::new()))
            .height(Length::Fixed(EMPTY_HEIGHT))
            .into();
    }
    let line = row![
        ui::line(
            look,
            Role::Body,
            Ink::Text3,
            "Nothing matches these filters."
        ),
        ui::btn(look, Kind::Ghost, "Clear filters")
            .size(ui::Size::Sm)
            .on_press(act(Bm::ClearFilters)),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    container(line)
        .padding(Padding::from([ui::tokens::SP6, ui::tokens::SP3]))
        .into()
}

fn skeleton(look: &Look) -> Element<'static, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP_H);
    for _ in 0..SKELETON_ROWS {
        rows = rows.push(ui::board_skeleton(look));
    }
    column![ui::skeleton(look, Length::Fixed(120.0), 10.0), rows]
        .spacing(ui::tokens::SP2)
        .into()
}

fn body(app: &App, model: &TeamBoardViewModel, look: &Look) -> Element<'static, Msg> {
    let state = &app.team_board;
    let waiting = coming(app);
    let nothing_yet = if state.tab == BoardTab::Items {
        model.items.is_empty()
    } else {
        model.prs.is_empty()
    };
    if nothing_yet && waiting.is_some() {
        return skeleton(look);
    }
    if state.data.is_none() {
        return Space::new().height(Length::Shrink).into();
    }
    let sections = if state.tab == BoardTab::Items {
        team_board_items::item_sections(app, model, look)
    } else {
        team_board_pulls::pull_sections(app, model, look)
    };
    let mut out = column![sections].spacing(ui::tokens::SP5);
    if let Some(label) = waiting {
        out = out.push(ui::loading(look, label));
    }
    out.into()
}

/// What the open tab still waits for, by source name; None when its lists are all in.
pub(super) fn coming(app: &App) -> Option<String> {
    let state = &app.team_board;
    if state.planning {
        return Some("Looking for your projects…".to_string());
    }
    let names: Vec<&str> = state
        .sources
        .iter()
        .filter(|source| !app.settings.devops_hidden_project_ids.contains(&source.id))
        .filter(|source| {
            state.pending.iter().any(|pending| match pending {
                Pending::Pulls(id) => state.tab == BoardTab::PullRequests && *id == source.id,
                Pending::Items(group) => state.tab == BoardTab::Items && *group == source.group,
                Pending::Detail(..) => false,
            })
        })
        .map(|source| source.name.as_str())
        .collect();
    (!names.is_empty()).then(|| format!("Reading {}…", names.join(", ")))
}

/// A block of the page, held to the reading width.
fn column_of(content: Element<'static, Msg>, top: f32, bottom: f32) -> Element<'static, Msg> {
    container(content)
        .max_width(BOARD_WIDTH)
        .width(Length::Fill)
        .padding(Padding {
            top,
            right: ui::tokens::SP6,
            bottom,
            left: ui::tokens::SP6,
        })
        .into()
}

fn page(app: &App, palette: Palette, width: f32) -> Element<'static, Msg> {
    let look = Look::new(palette);
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    let inner = width.min(BOARD_WIDTH) - 2.0 * ui::tokens::SP6;
    let mut content = column![
        header(app, &model, &look, width),
        ui::seam(&look),
        column_of(toolbar(app, &look, inner), ui::tokens::SP3, 0.0),
    ];
    if let Some(notice) = notice(app, &look) {
        content = content.push(column_of(notice, ui::tokens::SP3, 0.0));
    }
    content = content.push(column_of(
        body(app, &model, &look),
        ui::tokens::SP4,
        ui::tokens::SP8,
    ));
    container(ui::scroll_named(&look, SCROLL_ID, content))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Renders the Board from state only; provider and filesystem work runs in `app::team_board`.
pub fn view(app: &App, palette: Palette) -> Element<'_, Msg> {
    responsive(move |size| page(app, palette, size.width)).into()
}
