//! A pane put together: header, the plan and recap lines, the terminal, the line about the last reply and the footer.

use super::{chat_turns, pane_foot};
use crate::app::quiet::{self, QuietMsg, CARRY_HEIGHT, PLAN_HEIGHT, RECAP_HEIGHT, REPLY_HEIGHT};
use crate::app::turns::{RewindMsg, TurnMsg};
use crate::app::{App, CarryOnMsg, Msg};
use crate::pane::Pane;
use crate::turn_cards::TurnSummary;
use crate::turns_state::Commit;
use crate::ui::pane::{Edge, Ring};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length, Padding, Rectangle};

fn quiet_msg(message: QuietMsg) -> Msg {
    Msg::Quiet(message)
}

fn line<'a>(content: impl Into<Element<'a, Msg>>, height: f32) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(Padding::from([0.0, ui::tokens::SP3]))
        .align_y(iced::alignment::Vertical::Center)
        .clip(true)
        .into()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn frame<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    focused: bool,
    rect: Rectangle,
    look: &Look,
    header: Element<'a, Msg>,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let session = pane.snapshot.session;
    let chrome = quiet::chrome(app, session);
    let quiet_on = app.settings.appearance.quiet();
    let dim = crate::app::background::shown_dim(app);
    let mut top = column![];
    if let Some((done, total, current)) = quiet::plan(app, session) {
        top = top.push(plan_line(look, done, total, current, rect.width));
    }
    if let Some(at) = quiet::carry(app, session) {
        top = top.push(carry_line(look, session, at));
    }
    // The chat already ends with the reply the recap repeats.
    let recap = quiet::recap(app, session).filter(|_| !app.chat.shown(session));
    let room = (rect.width - 2.0 * ui::tokens::SP3).max(0.0);
    let started = match quiet::recap(app, session) {
        Some(_) => None,
        None => crate::app::knowledge_started::line(app, session),
    };
    if let Some(words) = recap {
        let words = ui::fit_width(words, room, Role::Secondary, None);
        top = top.push(line(
            ui::line(look, Role::Secondary, Ink::Text3, words),
            RECAP_HEIGHT,
        ));
    }
    // What the session was given stands on the recap's line until there is one; a press shows the facts.
    if let Some(words) = started {
        let words = ui::fit_width(&words, room, Role::Secondary, None);
        let facts = Msg::Sidebar(crate::app::sidebar::SidebarMsg::PaneFacts(session.0));
        let words = ui::line(look, Role::Secondary, Ink::Text3, words);
        top = top.push(line(ui::opens(words, facts), RECAP_HEIGHT));
    }
    // An ended session and one with a question both wait for the person.
    let waits =
        pane.ended() || super::pane_head::state_of(app, pane) == crate::frame::model::State::Needs;
    let foot = pane_foot::pane_foot(app, pane, i, rect.width, look);
    let single = crate::app::sessions::single(app.layout);
    let edge = Edge {
        ring: match (waits, single, focused) {
            (true, ..) => Ring::Waits,
            (_, true, _) if super::sessions::strip::ringed(app) && !look.sharp() => Ring::Rest,
            (_, true, _) => Ring::None,
            (_, _, true) => Ring::Focused,
            _ => Ring::Rest,
        },
        joined: if single {
            super::sessions::strip::joins(app, rect.width)
        } else {
            (false, false)
        },
    };
    if !quiet_on {
        // On Front page and Pixel its lines stand in the header, over the rule.
        let (header, mut content) = if look.sharp() {
            (column![header, top].into(), column![body])
        } else {
            (header, column![top, body])
        };
        if let Some(foot) = foot {
            content = content.push(foot);
        }
        return ui::pane_frame(
            look,
            edge,
            header,
            content.into(),
            (rect.width, rect.height),
            dim,
        );
    }
    let mut content = column![header, top, ui::pane::quiet_body(look, body, dim)];
    if chrome.reply > 0.0 {
        content = content.push(reply_line(app, pane, i, rect.width, look));
    }
    if let Some(foot) = foot {
        content = content.push(foot);
    }
    let mut content: Element<'a, Msg> = content.into();
    if app.quiet.commit == Some(session) {
        if let Some(card) = commit_box(app, pane, look) {
            content = stack![content, card].into();
        }
    }
    ui::pane::quiet_frame(look, edge, content, (rect.width, rect.height), dim)
}

fn carry_line<'a>(look: &Look, session: SessionId, at: i64) -> Element<'a, Msg> {
    let words = format!("Continues at {}", super::chat_dock::clock(at));
    let cancel = ui::btn(look, Kind::Ghost, "Cancel")
        .size(ui::Size::Xs)
        .on_press(Msg::CarryOn(CarryOnMsg::Cancel(session)));
    let bar = row![ui::line(look, Role::Secondary, Ink::Text2, words), cancel]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    line(bar, CARRY_HEIGHT)
}

fn plan_line<'a>(
    look: &Look,
    done: usize,
    total: usize,
    current: &str,
    width: f32,
) -> Element<'a, Msg> {
    let count = format!("{done}/{total}");
    let words = ui::fit_width(current, width * 0.55, Role::Secondary, None);
    let share = done as f32 / total.max(1) as f32;
    let bar = row![
        ui::line(look, Role::Secondary, Ink::Accent, count),
        ui::line(look, Role::Secondary, Ink::Text2, words),
        ui::bar(look, Some(share), ui::BarSize::Sm, ui::Level::Normal, false),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    line(bar, PLAN_HEIGHT)
}

fn summary_of<'a>(app: &'a App, pane: &Pane) -> Option<&'a TurnSummary> {
    app.quiet
        .replies
        .get(&pane.snapshot.session)?
        .summary
        .as_ref()
}

fn reply_line<'a>(app: &App, pane: &Pane, i: usize, width: f32, look: &Look) -> Element<'a, Msg> {
    let session = pane.snapshot.session;
    let Some(summary) = summary_of(app, pane) else {
        let none = ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "The last reply edited no files",
        );
        return line(none, REPLY_HEIGHT);
    };
    let key = (session, summary.key.clone());
    let committed = app
        .turns
        .cards
        .get(&key)
        .and_then(|card| match &card.commit {
            Commit::Done { hash, .. } => Some(hash.clone()),
            _ => None,
        });
    let count = summary.files.len();
    let words = if width < 420.0 {
        format!("{count} {}", if count == 1 { "file" } else { "files" })
    } else {
        format!(
            "Last reply edited {count} {}",
            if count == 1 { "file" } else { "files" }
        )
    };
    let mut bar = row![
        ui::icon_ink(look, icons::TOOL_EDIT, ui::tokens::ICON_SM, Ink::Text3),
        ui::line(look, Role::Secondary, Ink::Text2, words),
        ui::line(
            look,
            Role::MonoSm,
            Ink::Done,
            format!("+{}", summary.added())
        ),
        ui::line(
            look,
            Role::MonoSm,
            Ink::Danger,
            format!("−{}", summary.removed())
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if let Some(hash) = committed.as_ref().filter(|_| width >= 560.0) {
        let done = format!("Committed {hash}");
        bar = bar.push(ui::line(look, Role::Secondary, Ink::Text2, done));
    }
    bar = bar.push(Space::new().width(Length::Fill));
    let act = |label: &'static str, message: Msg| {
        ui::btn(look, Kind::Ghost, label)
            .size(ui::Size::Sm)
            .on_press(message)
    };
    bar = bar.push(act("Review", Msg::OpenPaneGit(i)));
    if committed.is_none() {
        let commit = if width < 560.0 {
            "Commit"
        } else {
            "Commit this reply"
        };
        bar = bar.push(act(commit, quiet_msg(QuietMsg::Commit(session))));
        if app.turns.rewind.refs.contains_key(&summary.key) {
            let undo = TurnMsg::Rewind(RewindMsg::Undo(key));
            bar = bar.push(act("Undo", Msg::Turn(undo)));
        }
    }
    line(bar, REPLY_HEIGHT)
}

/// The reply's card with its commit box, floating over the terminal above the reply line.
fn commit_box<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Option<Element<'a, Msg>> {
    let summary = summary_of(app, pane)?;
    let key = (pane.snapshot.session, summary.key.clone());
    let folder = &pane.launch.as_ref()?.cwd;
    let close = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        Some(quiet_msg(QuietMsg::Close)),
    );
    let card = chat_turns::card(app, look, key, summary, folder);
    let body = column![
        row![Space::new().width(Length::Fill), close],
        ui::scroll(look, card)
    ];
    Some(
        container(ui::pane::floating(look, body.into()))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: ui::pane::QUIET_HEADER,
                right: ui::tokens::SP2,
                bottom: REPLY_HEIGHT,
                left: ui::tokens::SP2,
            })
            .align_y(iced::alignment::Vertical::Bottom)
            .into(),
    )
}
