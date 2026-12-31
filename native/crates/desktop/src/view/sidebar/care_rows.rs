//! The sidebar rows of pinned, snoozed and renamed sessions.

use super::rows::send;
use super::Data;
use crate::app::care::{CareMsg, NAME_ID};
use crate::app::sidebar::{Hover, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{status_line, Session};
use crate::pane::Pane;
use crate::ui::frame::{cut_line, row_shell, RowSpec};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{container, row};
use iced::{Alignment, Element, Length, Padding};

pub(super) fn care(msg: CareMsg) -> Msg {
    send(SidebarMsg::Care(msg))
}

/// The row being renamed: the agent mark and the name field.
pub(super) fn renaming<'a>(
    look: &Look,
    mark: Element<'a, Msg>,
    typed: &str,
    left: f32,
) -> Element<'a, Msg> {
    let field = ui::field(look, "Session name", typed)
        .on_input(|text| care(CareMsg::RenameText(text)))
        .on_submit(care(CareMsg::RenameSave))
        .compact()
        .id(NAME_ID.into());
    container(
        row![mark, field]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
    )
    .height(Length::Fill)
    .align_y(iced::alignment::Vertical::Center)
    .padding(Padding {
        left,
        right: ui::tokens::SP2,
        ..Padding::ZERO
    })
    .into()
}

/// What hovering a row says when the row itself cannot: the account, the tag, the note and where it is pinned.
pub(super) fn tip(
    data: &Data,
    session: &Session,
    pane: &Pane,
    pinned: bool,
    account: Option<String>,
) -> Option<String> {
    let mine = &pane.mine;
    let project = data.projects.iter().find(|p| p.id == session.project);
    let project = project.filter(|_| pinned);
    if mine.tag.is_none() && mine.note.is_none() && project.is_none() && account.is_none() {
        return None;
    }
    let mut lines = vec![session.title.clone()];
    if let Some(tag) = mine.tag {
        lines.push(format!("Tag: {}", tag.label()));
    }
    lines.push(status_line(session.state, 0));
    lines.extend(account);
    if let Some(note) = &mine.note {
        lines.push(format!("Next: {}", note.text));
    }
    if let Some(project) = project {
        lines.push(format!("Pinned in {}", project.name));
    }
    Some(lines.join("\n"))
}

/// What a project whose sessions are all pinned says instead of offering to start one.
pub(super) fn pinned_above(app: &App, data: &Data, project: &str) -> Option<String> {
    let count = data
        .sessions
        .iter()
        .filter(|s| s.project == project)
        .filter(|s| app.panes.get(s.pane).is_some_and(|p| p.mine.starred))
        .count();
    let plural = if count == 1 { "" } else { "s" };
    (count > 0).then(|| format!("{count} session{plural}, pinned above"))
}

/// A quiet sentence under a project.
pub(super) fn note<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    container(ui::line(look, Role::Secondary, Ink::Text3, words))
        .height(Length::Fill)
        .padding(Padding {
            left: ui::tokens::SP6 + ui::tokens::SP4,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

pub(super) fn snoozed_head<'a>(app: &App, look: &Look, count: usize) -> Element<'a, Msg> {
    let way = if app.sidebar.care.snoozed_open {
        "Hide"
    } else {
        "Show"
    };
    row![
        container(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("Snoozed ({count})")
        ))
        .width(Length::Fill)
        .padding(Padding {
            left: ui::tokens::SP3,
            ..Padding::ZERO
        }),
        ui::btn(look, ui::Kind::Ghost, way)
            .size(ui::Size::Sm)
            .on_press(care(CareMsg::ToggleSnoozed)),
    ]
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn finished_head<'a>(
    app: &App,
    look: &Look,
    id: &str,
    count: usize,
    selected: bool,
) -> Element<'a, Msg> {
    let open = app
        .settings
        .sidebar
        .finished_is_open(id, !app.sidebar.filter.trim().is_empty());
    let hover = Hover::Finished(id.to_string());
    let face = row![
        // As wide as the project's icon above, so the words line up with its name.
        container(ui::icon_ink(
            look,
            if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            },
            ui::tokens::ICON_SM,
            Ink::Text3,
        ))
        .center_x(Length::Fixed(20.0)),
        container(ui::line(look, Role::Secondary, Ink::Text3, "Finished")).width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, count.to_string()),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    row_shell(
        look,
        face,
        None,
        RowSpec {
            foot: 0.0,
            height: 28.0,
            indent: ui::tokens::SP3,
            selected,
            on_press: Msg::Sidebar(SidebarMsg::FinishedFold(id.to_string())),
            on_enter: Msg::Sidebar(SidebarMsg::Enter(hover.clone())),
            on_exit: Msg::Sidebar(SidebarMsg::Leave(hover)),
            on_context: None,
        },
    )
}

pub(super) fn snoozed<'a>(app: &'a App, look: &Look, session: &Session) -> Element<'a, Msg> {
    let until = app
        .panes
        .get(session.pane)
        .and_then(|p| p.mine.snooze.as_ref())
        .map_or(String::new(), |s| s.label.clone());
    row![
        container(cut_line(
            look,
            Role::Secondary,
            Ink::Text2,
            session.title.clone()
        ))
        .width(Length::Fill)
        .clip(true),
        ui::line(look, Role::Caption, Ink::Text3, until),
        ui::btn(look, ui::Kind::Ghost, "Wake")
            .size(ui::Size::Sm)
            .on_press(care(CareMsg::Wake(session.id))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .padding(Padding {
        left: ui::tokens::SP3,
        ..Padding::ZERO
    })
    .into()
}
