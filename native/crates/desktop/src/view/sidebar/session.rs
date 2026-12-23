//! A session's row: agent mark, title and time, then its state.

use super::rows::send;
use super::{menu_top, open, Data};
use crate::app::sidebar::{Hover, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{session_time, status_line, State};
use crate::ui::frame::{cut_line, row_shell, RowSpec};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, Tone};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

/// Where a session's row is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Listing {
    Own,
    Dimmed,
    Waiting,
}

pub(super) fn session<'a>(
    app: &'a App,
    look: &Look,
    data: &Data,
    at: usize,
    s: usize,
    listing: Listing,
) -> Element<'a, Msg> {
    let session = &data.sessions[s];
    let Some(pane) = app.panes.get(session.pane) else {
        return Space::new().into();
    };
    let hover = Hover::Session(session.id);
    let hovered = app.sidebar.hover.as_ref() == Some(&hover) && listing != Listing::Waiting;
    let mark = super::super::pane_head::mark_box(look, app, pane.kind);
    let ink = if listing == Listing::Dimmed {
        Ink::Text3
    } else {
        Ink::Text
    };
    let mut title = row![cut_line(look, Role::Body, ink, session.title.clone())]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let time = session_time(session.state, session.secs);
    if !hovered && !time.is_empty() && listing != Listing::Dimmed {
        title = title.push(ui::line(look, Role::Caption, Ink::Text3, time));
    }
    let second: Element<'a, Msg> = match listing {
        Listing::Waiting => {
            let ask = crate::mini::permission_prompt(pane).unwrap_or_else(|| "Needs you".into());
            let project = data
                .projects
                .iter()
                .find(|p| p.id == session.project)
                .map_or(String::new(), |p| format!(" · {}", p.name));
            cut_line(look, Role::Secondary, Ink::Needs, format!("{ask}{project}"))
        }
        Listing::Dimmed => pill(look, Tone::Muted, "Waiting, listed above".into(), false),
        Listing::Own => {
            let tone = match session.state {
                State::Needs => Tone::Needs,
                State::Working => Tone::Accent,
                State::Done => Tone::Done,
                State::Exited => Tone::Error,
                State::Idle => Tone::Muted,
            };
            let words = status_line(session.state, 0);
            let mut line = row![pill(look, tone, words, session.state == State::Working)]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center);
            let progress = app
                .todo_feed
                .get(&pane.snapshot.session)
                .map(crate::app::todo_feed::progress_line);
            if let Some(words) = progress.or_else(|| ops_line(app, pane)) {
                line = line.push(ui::line(look, Role::Caption, Ink::Accent, words));
            }
            line.into()
        }
    };
    // Both lines end before the buttons that show on hover.
    let tray = if hovered { 2.0 * ui::tokens::H_SM } else { 0.0 };
    let words = container(column![title, second].spacing(2).width(Length::Fill))
        .width(Length::Fill)
        .padding(Padding {
            right: tray,
            ..Padding::ZERO
        })
        .clip(true);
    let face = row![mark, words]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Start)
        .padding(Padding::from([6.0, 0.0]));
    let top = menu_top(&data.rows, at, app.sidebar.scroll);
    let menu = open(Menu::Session(session.id, top));
    let actions = hovered.then(|| {
        row![
            ui::icon_btn(
                look,
                icons::MORE,
                "Session actions",
                IconSize::Sm,
                false,
                Some(menu.clone())
            ),
            ui::icon_btn(
                look,
                icons::CLOSE,
                "Close session",
                IconSize::Sm,
                false,
                Some(send(SidebarMsg::Close(session.id)))
            ),
        ]
        .into()
    });
    // A session sits in from its project; a waiting one has no project above it.
    let (inset, indent) = if listing == Listing::Waiting {
        (0.0, ui::tokens::SP3)
    } else {
        (ui::tokens::SP4, ui::tokens::SP6)
    };
    let card = row_shell(
        look,
        face,
        actions,
        RowSpec {
            height: data.rows[at].height(),
            indent,
            selected: session.pane == app.focused && listing == Listing::Own,
            on_press: send(SidebarMsg::Open(session.id)),
            on_enter: send(SidebarMsg::Enter(hover.clone())),
            on_exit: send(SidebarMsg::Leave(hover)),
            on_context: Some(menu),
        },
    );
    let card = match crate::view::care::note_line(app, session.pane) {
        Some(note) => ui::tip_on(look, card, note),
        None => card,
    };
    container(card)
        .padding(Padding {
            left: inset,
            ..Padding::ZERO
        })
        .into()
}

/// The plan and the running agents the session's operations snapshot reports, if it has either.
fn ops_line(app: &App, pane: &crate::pane::Pane) -> Option<String> {
    let snapshot = app
        .ops
        .snapshots
        .iter()
        .find(|snapshot| pane.agent_session.as_deref() == Some(snapshot.session_id.as_str()))?;
    let plan = snapshot
        .plan
        .as_ref()
        .map(|(_, done, total)| format!("Plan {done:.0}/{total:.0}"));
    let agents = snapshot.running_agents;
    let plural = if agents == 1 { "" } else { "s" };
    match (plan, agents) {
        (plan, 0) => plan,
        (Some(plan), _) => Some(format!("{plan} · {agents} agent{plural}")),
        (None, _) => Some(format!("{agents} running agent{plural}")),
    }
}

fn pill<'a>(look: &Look, tone: Tone, words: String, dot: bool) -> Element<'a, Msg> {
    let chip = ui::chip(look, tone, words).size(ui::ChipSize::Sm);
    if dot {
        chip.dot().into()
    } else {
        chip.into()
    }
}
