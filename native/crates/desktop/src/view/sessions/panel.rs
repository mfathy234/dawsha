//! The session's panel, beside the one session of the Side panel layout or docked beside the grid.

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::turns::TurnMsg;
use crate::app::{App, Layout, Msg, PaneGitStatus};
use crate::pane::Pane;
use crate::sessions_prefs::SideTab;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length};

fn icon_of(tab: SideTab) -> icons::Icon {
    match tab {
        SideTab::Session => icons::INFO,
        SideTab::Changes => icons::DIFF,
        SideTab::Plan => icons::TAB_LIST,
        SideTab::Checks => icons::CIRCLE_CHECK,
        SideTab::InChat => icons::INVENTORY,
        SideTab::Http => icons::NAV_HTTP,
    }
}

/// The panel, `width` wide: the card with its resize edge, or the folded rail.
pub(in crate::view) fn panel<'a>(app: &'a App, p: Palette, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let docked = app.layout != Layout::Panel;
    if !docked && !app.side_shown(app.sessions_room()) {
        let show = ui::icon_btn(
            &look,
            icons::CHEVRON_LEFT,
            "Show the session panel",
            IconSize::Md,
            false,
            Some(send(SessionsMsg::PanelOpen(true))),
        );
        let rail = container(show).center_x(Length::Fill).padding(4);
        return container(ui::sessions::plain_card(&look, rail))
            .width(Length::Fixed(width))
            .height(Length::Fill)
            .into();
    }
    let tab = app.settings.sessions.panel_tab;
    let close = ui::icon_btn(
        &look,
        icons::CLOSE,
        "Close the session panel",
        IconSize::Sm,
        false,
        Some(if docked {
            Msg::TogglePanel
        } else {
            send(SessionsMsg::PanelOpen(false))
        }),
    );
    let mut head = row![
        ui::line(&look, Role::SectionTitle, Ink::Text, tab.label()),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if !docked {
        let grid = ui::btn(&look, Kind::Ghost, "Back to grid")
            .size(ui::Size::Sm)
            .on_press(Msg::SetLayout(Layout::Grid));
        head = head.push(grid);
    }
    let head = head.push(close);
    let tabs = ui::panel_tabs(
        &look,
        SideTab::ALL
            .into_iter()
            .map(|each| ui::PanelTabItem {
                icon: icon_of(each),
                label: each.short(),
                selected: each == tab,
                count: count_of(app, each),
                on_press: send(SessionsMsg::Tab(each)),
            })
            .collect(),
    );
    let body = match (app.panes.get(app.focused), tab) {
        (None, _) => ui::empty_line(&look, "No session is open."),
        (Some(_), SideTab::Session) => crate::view::session::session_body(app, p),
        (Some(pane), SideTab::Changes) => changes(app, pane, &look),
        (Some(pane), SideTab::Plan) => plan(app, pane, &look),
        (Some(pane), SideTab::Checks) => super::checks::checks(app, pane, &look),
        (Some(_), SideTab::InChat) => crate::view::in_chat::in_chat_body(app, p, width),
        (Some(pane), SideTab::Http) => super::http::calls(app, pane, &look),
    };
    let edge =
        ui::sessions::resize_edge(send(SessionsMsg::ResizeStart), send(SessionsMsg::ResizeEnd));
    row![
        edge,
        ui::sessions::side_card(&look, head.into(), tabs, body)
    ]
    .width(Length::Fixed(width + crate::theme::GAP))
    .height(Length::Fill)
    .into()
}

/// The small number beside a tab's icon.
fn count_of(app: &App, tab: SideTab) -> String {
    let Some(pane) = app.panes.get(app.focused) else {
        return String::new();
    };
    let session = pane.snapshot.session;
    match tab {
        SideTab::Changes => match status(app, pane) {
            Some(PaneGitStatus::Ready(status)) if !status.info.files.is_empty() => {
                status.info.files.len().to_string()
            }
            _ => String::new(),
        },
        SideTab::Plan => app
            .todo_plans
            .get(&session)
            .filter(|steps| !steps.is_empty())
            .map_or_else(String::new, |steps| {
                let done = steps
                    .iter()
                    .filter(|step| step.status == "completed")
                    .count();
                format!("{done}/{}", steps.len())
            }),
        SideTab::Checks if super::checks::running(app, session) => "…".to_owned(),
        SideTab::Http => match super::http::waiting(app, session) {
            0 => String::new(),
            n => n.to_string(),
        },
        _ => String::new(),
    }
}

/// The git status of the pane's folder, as the header reads it.
pub(super) fn status<'a>(app: &'a App, pane: &Pane) -> Option<&'a PaneGitStatus> {
    let launch = pane.launch.as_ref()?;
    app.pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))
}

fn changes<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let status = match status(app, pane) {
        Some(PaneGitStatus::Ready(status)) => status,
        Some(PaneGitStatus::Failed(error)) => {
            return ui::tc(look, Role::Secondary, Ink::Danger, error.clone()).into()
        }
        Some(PaneGitStatus::NotRepository) => {
            return ui::empty_line(look, "This folder is not a Git repository.")
        }
        None => return ui::empty_line(look, "Reading the folder's changes."),
    };
    let files = &status.info.files;
    if files.is_empty() {
        return nothing(
            look,
            "No changes yet.",
            "Files a reply changes show up here.",
        );
    }
    let count = files.len();
    let added: u64 = files.iter().filter_map(|file| file.added).sum();
    let removed: u64 = files.iter().filter_map(|file| file.removed).sum();
    let plural = if count == 1 { "file" } else { "files" };
    let line = row![
        ui::tc(
            look,
            Role::Body,
            Ink::Text,
            format!("{count} {plural} changed in this session")
        ),
        ui::tc(look, Role::Body, Ink::Done, format!("+{added}")),
        ui::tc(look, Role::Body, Ink::Danger, format!("−{removed}")),
    ]
    .spacing(ui::tokens::SP2);
    let folder = pane
        .launch
        .as_ref()
        .map_or_else(String::new, |launch| launch.cwd.clone());
    let actions = row![
        ui::btn(look, Kind::Default, "Review changes")
            .size(ui::Size::Sm)
            .on_press(Msg::Turn(TurnMsg::Review(folder))),
        ui::btn(look, Kind::Default, "Open in Files")
            .size(ui::Size::Sm)
            .on_press(Msg::OpenPaneGit(app.focused)),
    ]
    .spacing(ui::tokens::SP2);
    column![line.wrap(), actions]
        .spacing(ui::tokens::SP3)
        .into()
}

/// A tab with nothing to show yet, and what will fill it.
fn nothing<'a>(look: &Look, title: &'static str, hint: &'static str) -> Element<'a, Msg> {
    column![
        ui::tc(look, Role::Body, Ink::Text, title),
        ui::tc(look, Role::Secondary, Ink::Text3, hint),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn plan<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let Some(steps) = app
        .todo_plans
        .get(&pane.snapshot.session)
        .filter(|steps| !steps.is_empty())
    else {
        return nothing(
            look,
            "No plan yet.",
            "When the agent writes a to-do list, it shows up here.",
        );
    };
    let done = steps.iter().filter(|s| s.status == "completed").count();
    let head = if done < steps.len() {
        format!("{done} of {} done", steps.len())
    } else {
        format!("All {} done", steps.len())
    };
    let mut list = Column::new().spacing(ui::tokens::SP2).push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text3,
        head,
    ));
    for step in steps {
        let (icon, ink, words) = match step.status.as_str() {
            "completed" => (icons::CHECK, Ink::Text3, &step.label),
            "in_progress" => (
                icons::CHEVRON_RIGHT,
                Ink::Text,
                step.active.as_ref().unwrap_or(&step.label),
            ),
            _ => (icons::MINUS, Ink::Text2, &step.label),
        };
        list = list.push(
            row![
                ui::icon_ink(look, icon, ui::tokens::ICON_SM, ink),
                ui::tc(look, Role::Body, ink, words.clone()).width(Length::Fill),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    list.into()
}
