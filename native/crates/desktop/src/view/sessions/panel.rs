//! The Side panel beside the one session of the Side panel layout: its context, changes and plan.

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg, PaneGitStatus};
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
    }
}

/// The panel, `width` wide: the card with its resize edge, or the folded rail.
pub(in crate::view) fn panel<'a>(app: &'a App, p: Palette, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    if !app.settings.sessions.panel_open {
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
    let fold = ui::icon_btn(
        &look,
        icons::PANEL_RIGHT,
        "Hide the session panel",
        IconSize::Md,
        false,
        Some(send(SessionsMsg::PanelOpen(false))),
    );
    let head = row![
        ui::line(&look, Role::SectionTitle, Ink::Text, tab.label()),
        Space::new().width(Length::Fill),
        fold
    ]
    .align_y(Alignment::Center);
    let tabs = ui::panel_tabs(
        &look,
        SideTab::ALL
            .into_iter()
            .map(|each| ui::PanelTabItem {
                icon: icon_of(each),
                label: each.label(),
                selected: each == tab,
                on_press: send(SessionsMsg::Tab(each)),
            })
            .collect(),
    );
    let body = match (app.panes.get(app.focused), tab) {
        (None, _) => ui::empty_line(&look, "No session is open."),
        (Some(_), SideTab::Session) => crate::view::session::session_body(app, p),
        (Some(pane), SideTab::Changes) => changes(app, pane, &look),
        (Some(pane), SideTab::Plan) => plan(app, pane, &look),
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
        return ui::empty_line(look, "No changes in this folder.");
    }
    let width = app.settings.sessions.panel_width;
    let mut list = Column::new().spacing(ui::tokens::SP2);
    for file in files.iter().take(100) {
        let counts = format!(
            "+{} -{}",
            file.added.unwrap_or(0),
            file.removed.unwrap_or(0)
        );
        let room = width - 96.0 - ui::text_width(&counts, Role::MonoSm, None);
        let path = ui::fit_width(&file.path, room.max(80.0), Role::MonoSm, None);
        list = list.push(
            row![
                ui::line(look, Role::MonoSm, Ink::Text, path),
                Space::new().width(Length::Fill),
                ui::line(look, Role::MonoSm, Ink::Text3, counts),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    if files.len() > 100 {
        let rest = format!("and {} more", files.len() - 100);
        list = list.push(ui::tc(look, Role::Secondary, Ink::Text3, rest));
    }
    let open = ui::btn(look, Kind::Default, "Open in Git")
        .size(ui::Size::Sm)
        .on_press(Msg::OpenPaneGit(app.focused));
    column![list, open].spacing(ui::tokens::SP4).into()
}

fn plan<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let Some(steps) = app
        .todo_plans
        .get(&pane.snapshot.session)
        .filter(|steps| !steps.is_empty())
    else {
        return ui::empty_line(look, "This session has no to-do list yet.");
    };
    let done = steps.iter().filter(|s| s.status == "completed").count();
    let head = format!("{done} of {} done", steps.len());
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
