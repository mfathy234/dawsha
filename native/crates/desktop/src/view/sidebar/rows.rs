//! The list's rows. Only those in view are built.

use super::care_rows;
use super::session::{session, Listing};
use super::{data, menu_top, open, Data};
use crate::app::sidebar::{Hover, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{project_state, ProjectState, State};
use crate::frame::rows::{visible, Row, GAP};
use crate::ui::frame::{cut_line, row_shell, RowSpec};
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use iced::widget::{column, container, row, scrollable, Space};
use iced::{Alignment, Element, Length, Padding};

pub(super) fn send(msg: SidebarMsg) -> Msg {
    Msg::Sidebar(msg)
}

/// The scrolling list, `height` pixels tall.
pub(super) fn list<'a>(app: &'a App, look: &Look, height: f32) -> Element<'a, Msg> {
    let data = data(app);
    let window = visible(&data.rows, app.sidebar.scroll, height);
    let mut list = column![Space::new().height(Length::Fixed(window.above))];
    for at in window.start..window.end {
        let item = &data.rows[at];
        let shown = container(one(app, look, &data, at)).height(Length::Fixed(item.height()));
        let gap = Space::new().height(Length::Fixed(GAP));
        let waiting = |at: usize| matches!(data.rows.get(at), Some(Row::Waiting(_)));
        // The waiting sessions and their heading sit on one tinted block.
        list = list.push(if waiting(at) && !waiting(at + 1) {
            column![ui::frame::needs_wash(look, shown, false, true), gap].width(Length::Fill)
        } else if waiting(at) || matches!(item, Row::NeedsHead(_)) {
            let first = matches!(item, Row::NeedsHead(_));
            column![ui::frame::needs_wash(
                look,
                column![shown, gap],
                first,
                false
            )]
            .width(Length::Fill)
        } else {
            column![shown, gap].width(Length::Fill)
        });
    }
    list = list.push(Space::new().height(Length::Fixed(window.below)));
    ui::scroll_watched(
        look,
        container(list).padding(Padding::from([0.0, ui::tokens::SP2])),
        |view: scrollable::Viewport| send(SidebarMsg::Scrolled(view.absolute_offset().y)),
    )
}

fn one<'a>(app: &'a App, look: &Look, data: &Data, at: usize) -> Element<'a, Msg> {
    match &data.rows[at] {
        Row::NeedsHead(count) => head(look, "Needs you", Ink::Needs, Some(count.to_string())),
        Row::Waiting(s) => session(app, look, data, at, *s, Listing::Waiting),
        Row::Head => projects_head(app, look),
        Row::Project { id, quiet } => project(app, look, data, at, id, *quiet),
        Row::Missing(id) => missing(look, id),
        Row::Session { at: s, dimmed } => {
            let listing = if *dimmed {
                Listing::Dimmed
            } else {
                Listing::Own
            };
            session(app, look, data, at, *s, listing)
        }
        Row::PinnedHead(count) => head(look, "Pinned", Ink::Text3, Some(count.to_string())),
        Row::Pinned(s) => session(app, look, data, at, *s, Listing::Pinned),
        Row::SnoozedHead(count) => care_rows::snoozed_head(app, look, *count),
        Row::FinishedHead { id, count } => {
            let selected = !app
                .settings
                .sidebar
                .finished_is_open(id, !app.sidebar.filter.trim().is_empty())
                && data.finished.iter().any(|session| {
                    session.project == id.as_str()
                        && app
                            .panes
                            .get(app.focused)
                            .is_some_and(|pane| pane.snapshot.session.0 == session.id)
                });
            care_rows::finished_head(app, look, id, *count, selected)
        }
        Row::Finished(s) => session(app, look, data, at, *s, Listing::Finished),
        Row::Snoozed(s) => care_rows::snoozed(app, look, &data.snoozed[*s]),
        Row::Closed(id) => closed_line(app, look, id),
        Row::Run(id) => super::runs::run_row(app, look, id),
        Row::RunTask(run, task) => super::runs::task_row(app, look, run, task),
        Row::NoSessions(id) => match care_rows::pinned_above(app, data, id) {
            Some(words) => care_rows::note(look, words),
            None => {
                let own = data
                    .projects
                    .iter()
                    .find(|p| &p.id == id)
                    .map_or(1, super::menus::default_launcher);
                no_sessions(look, id, data.missing.contains(id), own)
            }
        },
        Row::QuietLabel(count) => column![
            Space::new().height(Length::Fixed(ui::paper::or(34.0, 14.0))),
            container(
                row![
                    ui::line(look, not_open_role(), Ink::Text3, "Not open"),
                    ui::line(look, Role::Secondary, Ink::Text3, count.to_string()),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding(Padding::from([4.0, ui::tokens::SP3]))
        ]
        .into(),
        Row::Empty => empty(app, look, data),
        Row::Hidden(count) => {
            let plural = if *count == 1 { "" } else { "s" };
            ui::btn(
                look,
                ui::Kind::Ghost,
                format!("{count} project{plural} hidden. Show"),
            )
            .size(ui::Size::Sm)
            .on_press(send(SidebarMsg::HideEmpty(false)))
            .into()
        }
    }
}

/// Closed sessions fold into one line that opens the Resume list of the project.
fn closed_line<'a>(app: &App, look: &Look, id: &str) -> Element<'a, Msg> {
    let today = chrono::Local::now().date_naive();
    let day = |at: i64| {
        chrono::DateTime::from_timestamp_millis(at)
            .map(|at| at.with_timezone(&chrono::Local).date_naive())
    };
    let closed: Vec<_> = crate::app::tabs::closed_sessions(app)
        .into_iter()
        .filter(|k| k.project == id)
        .collect();
    let now = closed.iter().all(|k| day(k.closed_at) == Some(today));
    let words = format!("{} closed{}", closed.len(), if now { " today" } else { "" });
    let line = ui::btn(look, ui::Kind::Ghost, words)
        .size(ui::Size::Sm)
        .on_press(send(SidebarMsg::Resume(id.to_string())));
    container(line)
        .height(Length::Fill)
        .padding(Padding {
            left: ui::tokens::SP6,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

fn head<'a>(look: &Look, label: &'static str, ink: Ink, count: Option<String>) -> Element<'a, Msg> {
    let mut head = row![container(ui::line(look, Role::Secondary, ink, label)).width(Length::Fill)]
        .align_y(Alignment::Center);
    if let Some(count) = count {
        head = head.push(ui::line(look, Role::Secondary, ink, count));
    }
    container(head)
        .height(Length::Fill)
        .padding(Padding::from([0.0, ui::tokens::SP3]))
        .align_y(iced::alignment::Vertical::Bottom)
        .into()
}

/// The heading over the projects is a title where titles are handwritten.
fn head_role() -> Role {
    if ui::paper::on() {
        Role::SectionTitle
    } else {
        Role::Secondary
    }
}

/// Under it stand the projects without an open session: the same, but quieter.
fn not_open_role() -> Role {
    if ui::paper::on() {
        Role::Nav
    } else {
        Role::Secondary
    }
}

fn projects_head<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let y = super::list_top(app) + 90.0 - app.sidebar.scroll;
    let sort = ui::icon_btn(
        look,
        ui::frame_icons::SORT,
        "Sort and filter projects",
        IconSize::Md,
        matches!(app.sidebar.menu, Some(Menu::Sort(_))),
        Some(open(Menu::Sort(y))),
    );
    // Written by hand it is a title, in the ink titles have.
    let head_ink = if ui::paper::on() {
        Ink::Text
    } else {
        Ink::Text3
    };
    container(
        row![
            container(ui::line(look, head_role(), head_ink, "Projects")).width(Length::Fill),
            sort
        ]
        .align_y(Alignment::Center),
    )
    .height(Length::Fill)
    .padding(Padding {
        left: ui::tokens::SP3,
        ..Padding::ZERO
    })
    .align_y(iced::alignment::Vertical::Bottom)
    .into()
}

fn project<'a>(
    app: &'a App,
    look: &Look,
    data: &Data,
    at: usize,
    id: &str,
    quiet: bool,
) -> Element<'a, Msg> {
    let Some(project) = data.projects.iter().find(|p| p.id == id) else {
        return Space::new().into();
    };
    let hover = Hover::Project(id.to_string());
    let hovered = app.sidebar.hover.as_ref() == Some(&hover);
    let mut states: Vec<State> = data
        .sessions
        .iter()
        .filter(|s| s.project == id)
        .map(|s| s.state)
        .collect();
    states.extend(
        app.orch_runs()
            .iter()
            .filter(|run| crate::recent::same(&run.project, &project.folder))
            .map(|run| match run.asks_person() {
                Some(_) => State::Needs,
                None => State::Idle,
            }),
    );
    let tile = ui::frame::project_tile(look, &super::face_of(app, project), quiet);
    let ink = if quiet { Ink::Text2 } else { Ink::Text };
    let role = if quiet { Role::Nav } else { Role::Name };
    let mut face = row![tile, cut_line(look, role, ink, project.name.clone())]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if project.pinned {
        face = face.push(ui::icon_ink(
            look,
            icons::PIN,
            ui::tokens::ICON_SM,
            Ink::Text3,
        ));
    }
    if !hovered {
        if let Some(state) = project_state(&states) {
            let said = match state {
                ProjectState::Needs(words) => Some((words, Ink::Needs)),
                // Its sessions stand right under it and say so themselves.
                ProjectState::Working => None,
                ProjectState::Count(n) => Some((n.to_string(), Ink::Text3)),
            };
            if let Some((words, ink)) = said {
                face = face.push(ui::line(look, Role::Secondary, ink, words));
            }
        }
    } else {
        face = face.push(Space::new().width(Length::Fixed(2.0 * ui::tokens::H_SM)));
    }
    let top = menu_top(app, &data.rows, at, app.sidebar.scroll);
    let menu = open(Menu::Project(id.to_string(), top));
    let actions = hovered.then(|| {
        let own = super::menus::default_launcher(project);
        let start =
            (!data.missing.contains(id)).then(|| send(SidebarMsg::Start(id.to_string(), own)));
        row![
            ui::icon_btn(
                look,
                icons::PLUS,
                match own {
                    2 => "New Codex session",
                    3 => "New Antigravity session",
                    _ => "New Claude session",
                },
                IconSize::Sm,
                false,
                start
            ),
            ui::icon_btn(
                look,
                icons::MORE,
                "Project actions",
                IconSize::Sm,
                false,
                Some(menu.clone())
            ),
        ]
        .into()
    });
    let press = if quiet || data.zones.quiet.iter().any(|e| e.project.id == id) {
        SidebarMsg::Quiet(id.to_string())
    } else {
        SidebarMsg::Fold(id.to_string())
    };
    let shell = row_shell(
        look,
        face,
        actions,
        RowSpec {
            foot: ui::tokens::R_CONTROL,
            height: data.rows[at].height(),
            indent: ui::tokens::SP3,
            selected: false,
            on_press: send(press),
            on_enter: send(SidebarMsg::Enter(hover.clone())),
            on_exit: send(SidebarMsg::Leave(hover)),
            on_context: Some(menu),
        },
    );
    // The row's own buttons stand at its right while the pointer is on it.
    let buttons = if hovered {
        2.0 * ui::tokens::H_SM + ui::tokens::SP2
    } else {
        0.0
    };
    super::carried_project(app, look, id, shell, buttons, false)
}

fn missing<'a>(look: &Look, id: &str) -> Element<'a, Msg> {
    let line = row![
        ui::icon_ink(look, icons::FOLDER, ui::tokens::ICON_SM, Ink::Danger),
        container(ui::line(
            look,
            Role::Secondary,
            Ink::Danger,
            "Folder not found"
        ))
        .width(Length::Fill),
        ui::btn(look, ui::Kind::Default, "Locate…")
            .size(ui::Size::Sm)
            .on_press(send(SidebarMsg::Locate(id.to_string()))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    container(line)
        .height(Length::Fill)
        .padding(Padding {
            left: ui::tokens::SP6,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

fn no_sessions<'a>(look: &Look, id: &str, gone: bool, own: usize) -> Element<'a, Msg> {
    let start = (!gone).then(|| send(SidebarMsg::Start(id.to_string(), own)));
    container(
        row![
            ui::line(look, Role::Secondary, Ink::Text3, "No sessions."),
            ui::btn(look, ui::Kind::Ghost, "Start one")
                .size(ui::Size::Sm)
                .on_press_maybe(start),
        ]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        left: ui::tokens::SP7,
        ..Padding::ZERO
    })
    .into()
}

fn empty<'a>(app: &'a App, look: &Look, data: &Data) -> Element<'a, Msg> {
    let (message, hint, label, press) = if data.projects.is_empty() {
        (
            "No projects yet.",
            "A project is a folder your sessions start in.",
            "Add a project",
            Msg::PickFolder,
        )
    } else if app.sidebar.filter.trim().is_empty() {
        (
            "No project has a session.",
            "Projects without sessions are hidden.",
            "Show all projects",
            send(SidebarMsg::HideEmpty(false)),
        )
    } else {
        (
            "No project or session matches.",
            "Try a shorter word, or clear the filter.",
            "Clear filter",
            send(SidebarMsg::Filter(String::new())),
        )
    };
    column![
        ui::line(look, Role::Body, Ink::Text, message),
        ui::tc(look, Role::Secondary, Ink::Text3, hint),
        ui::btn(look, ui::Kind::Default, label)
            .size(ui::Size::Sm)
            .on_press(press),
    ]
    .spacing(ui::tokens::SP2)
    .padding(ui::tokens::SP2)
    .into()
}
