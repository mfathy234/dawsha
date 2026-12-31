//! A session's row: agent mark, title and time, then its state.

use super::care_rows;
use super::rows::send;
use super::{menu_top, open, Data};
use crate::app::sidebar::{Hover, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{session_time, status_line, State};
use crate::frame::rows::Row;
use crate::pane::Pane;
use crate::ui::frame::{cut_line, row_shell, RowSpec};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, Tone};
use dawsha_devops::watch_text::pr_line;
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

/// Where a session's row is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Listing {
    Own,
    Dimmed,
    Waiting,
    Pinned,
    Finished,
}

pub(super) fn session<'a>(
    app: &'a App,
    look: &Look,
    data: &Data,
    at: usize,
    s: usize,
    listing: Listing,
) -> Element<'a, Msg> {
    let session = if listing == Listing::Finished {
        &data.finished[s]
    } else {
        &data.sessions[s]
    };
    let Some(pane) = app.panes.get(session.pane) else {
        return Space::new().into();
    };
    let hover = Hover::Session(session.id);
    let hovered = app.sidebar.hover.as_ref() == Some(&hover) && listing != Listing::Waiting;
    let (mark, _) = super::super::pane_head::session_mark(look, app, pane);
    let renaming = app.sidebar.care.renaming.as_ref();
    let typed = renaming.filter(|(id, _)| *id == session.id && listing != Listing::Waiting);
    if let Some((_, typed)) = typed {
        // The mark stays where the row had it.
        let left = if listing == Listing::Pinned {
            ui::tokens::SP3
        } else {
            ui::tokens::SP4 + ui::tokens::SP6
        };
        return care_rows::renaming(look, mark, typed, left);
    }
    let ink = if matches!(listing, Listing::Dimmed | Listing::Finished) {
        Ink::Text3
    } else {
        Ink::Text
    };
    let mut title = row![cut_line(look, Role::Body, ink, session.title.clone())]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let time = session_time(session.state, session.secs);
    if !hovered && !time.is_empty() && !matches!(listing, Listing::Dimmed | Listing::Finished) {
        title = title.push(ui::line(look, Role::Caption, Ink::Text3, time));
    }
    let (disc, account) = crate::view::own_account::mark(app, look, pane).unzip();
    let second: Element<'a, Msg> = match listing {
        Listing::Waiting => {
            let lines = pane.reading_lines();
            let ask = crate::home_needs::needs_ask(&crate::pane::status_tail(&lines))
                .unwrap_or_else(|| "Needs you".into());
            let project = data
                .projects
                .iter()
                .find(|p| p.id == session.project)
                .map_or(String::new(), |p| format!(" · {}", p.name));
            cut_line(look, Role::Secondary, Ink::Needs, format!("{ask}{project}"))
        }
        Listing::Dimmed => pill(
            look,
            Tone::Muted,
            "Waiting, listed above".into(),
            false,
            None,
        ),
        // The group's head says Finished already; the row says why.
        Listing::Finished => {
            let pull = app.pr_watch.states.get(&session.id.to_string());
            cut_line(
                look,
                Role::Caption,
                Ink::Text3,
                pull.map_or_else(String::new, pr_line),
            )
        }
        Listing::Own | Listing::Pinned => {
            let tone = match session.state {
                State::Needs => Tone::Needs,
                State::Working => Tone::Working,
                State::Done => Tone::Done,
                State::Exited => Tone::Error,
                State::Idle => Tone::Muted,
            };
            let words = status_line(session.state, running_agents(app, pane));
            let mut line = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
            // The pull request takes the place of "Idle" and follows "Done".
            let pull = matches!(session.state, State::Done | State::Idle)
                .then(|| {
                    app.pr_watch
                        .states
                        .get(&pane.snapshot.session.0.to_string())
                })
                .flatten();
            if pull.is_none() || session.state != State::Idle {
                let dot = session.state == State::Working;
                line = line.push(pill(look, tone, words, dot, Some(session.id)));
            }
            if let Some(disc) = disc {
                line = line.push(disc);
            }
            if let Some(pull) = pull {
                let ink = if pull.failed_count > 0 {
                    Ink::Danger
                } else {
                    Ink::Text2
                };
                line = line.push(cut_line(look, Role::Caption, ink, pr_line(pull)));
            }
            let progress = crate::app::todo_feed::progress_line(app, pane.snapshot.session);
            if let Some(minutes) = crate::app::silence::silent_minutes(app, pane) {
                line = line.push(crate::view::pane_head::silent_mark(look, minutes));
            } else if let Some(words) = progress.or_else(|| ops_line(app, pane)) {
                line = line.push(cut_line(look, Role::Caption, Ink::Accent, words));
            } else if let Some(words) = started_line(app, pane) {
                line = line.push(cut_line(look, Role::Caption, Ink::Text3, words));
            }
            line.into()
        }
    };
    // Both lines end before the buttons that show on hover.
    let tray = if hovered { 2.0 * ui::tokens::H_SM } else { 0.0 };
    let words = container(
        column![title, second]
            .spacing(ui::paper::or(12.0, 2.0))
            .width(Length::Fill),
    )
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
    let top = menu_top(app, &data.rows, at, app.sidebar.scroll);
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
    let (inset, indent) = if matches!(listing, Listing::Waiting | Listing::Pinned) {
        (0.0, ui::tokens::SP3)
    } else {
        (ui::tokens::SP4, ui::tokens::SP6)
    };
    let card = row_shell(
        look,
        face,
        actions,
        RowSpec {
            foot: if listing == Listing::Waiting
                && !matches!(data.rows.get(at + 1), Some(Row::Waiting(_)))
            {
                ui::tokens::R_CARD
            } else {
                ui::tokens::R_CONTROL
            },
            height: data.rows[at].height(),
            indent,
            selected: app.orch.open.is_none()
                && session.pane == app.focused
                && matches!(listing, Listing::Own | Listing::Pinned),
            on_press: send(SidebarMsg::Open(session.id)),
            on_enter: send(SidebarMsg::Enter(hover.clone())),
            on_exit: send(SidebarMsg::Leave(hover)),
            on_context: Some(menu),
        },
    );
    let pinned = listing == Listing::Pinned;
    let card = match care_rows::tip(data, session, pane, pinned, account) {
        Some(tip) => ui::tip_beside(look, card, tip),
        None => card,
    };
    container(card)
        .padding(Padding {
            left: inset,
            ..Padding::ZERO
        })
        .into()
}

/// "Started with 12 facts about shop", while the session is new and has nothing else to say.
fn started_line(app: &App, pane: &Pane) -> Option<String> {
    let session = pane.snapshot.session;
    crate::app::knowledge_started::started(app, session).filter(|s| s.fresh())?;
    crate::app::knowledge_started::line(app, session)
}

/// The session's operations snapshot, matched by its saved agent session.
fn snapshot<'a>(app: &'a App, pane: &Pane) -> Option<&'a crate::ops_feed::OpsSnapshot> {
    app.ops
        .snapshots
        .iter()
        .find(|snapshot| pane.agent_session.as_deref() == Some(snapshot.session_id.as_str()))
}

/// How many agents the session runs, from what the "In this chat" tab reads.
pub(super) fn running_agents(app: &App, pane: &Pane) -> usize {
    snapshot(app, pane).map_or(0, |found| found.running_agents)
}

/// The plan the session's operations snapshot reports, if it has one.
fn ops_line(app: &App, pane: &Pane) -> Option<String> {
    snapshot(app, pane)?
        .plan
        .as_ref()
        .map(|(_, done, total)| format!("Plan {done:.0}/{total:.0}"))
}

fn pill<'a>(
    look: &Look,
    tone: Tone,
    words: String,
    dot: bool,
    of: Option<u64>,
) -> Element<'a, Msg> {
    let mut chip = ui::chip(look, tone, words).size(ui::ChipSize::Sm);
    if dot {
        chip = chip.dot();
    }
    if let Some(of) = of {
        chip = chip.eases(of);
    }
    chip.into()
}
