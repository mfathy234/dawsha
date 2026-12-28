//! One session's card on the board.

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg, PaneGitStatus};
use crate::frame::model::Session;
use crate::frame::project::Project;
use crate::notify_toast::Activation;
use crate::pane::Pane;
use crate::sessions_board::{age, Column as Lane};
use crate::ui::{self, BarSize, Ink, Kind, Level, Look, Role};
use iced::widget::{column, row, Column, Space};
use iced::{Alignment, Element, Length};

/// The room a test tag takes beside the project and branch.
const TAG: f32 = 96.0;
/// The tray's padding, the card's padding and borders.
const EDGES: f32 = 2.0 + 2.0 * ui::tokens::SP2 + 2.0 * ui::tokens::SP3 + 2.0;

/// The card of `session` in `lane`, inside a column `width` wide.
pub(super) fn card<'a>(
    app: &'a App,
    look: &Look,
    projects: &[Project],
    lane: Lane,
    session: &Session,
    width: f32,
) -> Element<'a, Msg> {
    let Some(pane) = app.panes.get(session.pane) else {
        return Space::new().into();
    };
    let room = (width - EDGES).max(80.0);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    let state = (lane == Lane::Reviewed).then(|| session.state.label().to_lowercase());
    let time = age(session.secs);
    let both = state
        .as_ref()
        .map(|state| format!("{state} {time}").trim().to_string());
    // The state goes down a line when it would cut the session's name.
    let dropped = both.as_ref().is_some_and(|both| {
        head_used(both) + ui::text_width(&session.title, Role::CardTitle, None) > room
    });
    let shown = both.filter(|_| !dropped).unwrap_or(time);
    body = body.push(head(app, look, lane, session, pane, shown, room));
    let project = projects
        .iter()
        .find(|p| p.id == session.project)
        .map_or_else(String::new, |p| p.name.clone());
    let branch = match super::panel::status(app, pane) {
        Some(PaneGitStatus::Ready(status)) => status.info.branch.clone(),
        _ => None,
    };
    let meta = [state.filter(|_| dropped), Some(project), branch]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let tag = test_tag(app, look, pane);
    if !meta.is_empty() || tag.is_some() {
        let space = if tag.is_some() { room - TAG } else { room };
        let meta = ui::fit_width(&meta, space, Role::Secondary, None);
        let mut line = row![
            ui::line(look, Role::Secondary, Ink::Text3, meta),
            Space::new().width(Length::Fill),
        ]
        .align_y(Alignment::Center);
        if let Some(tag) = tag {
            line = line.push(tag);
        }
        body = body.push(line);
    }
    if let Some(minutes) = crate::app::silence::silent_minutes(app, pane) {
        body = body.push(crate::view::pane_head::silent_mark(look, minutes));
    }
    if lane != Lane::Reviewed {
        if let Some(todo) = todo(app, look, pane, room) {
            body = body.push(todo);
        }
    }
    match lane {
        Lane::Needs => body = needs(look, pane, session, body, room),
        Lane::Working => {
            body = body.push(ui::sessions::card_well(look, tail(pane, room, 2)));
        }
        Lane::Done => body = done(app, look, pane, session, body),
        Lane::Reviewed => {}
    }
    let mood = if app.sessions.peek == Some(session.id) {
        ui::sessions::CardMood::Peeked
    } else if lane == Lane::Needs {
        ui::sessions::CardMood::Needs
    } else {
        ui::sessions::CardMood::Plain
    };
    let click = send(SessionsMsg::Click(session.id));
    let dragged = (lane == Lane::Done)
        .then(|| (send(SessionsMsg::Drag(session.id)), send(SessionsMsg::Drop)));
    ui::sessions::board_card(look, mood, body, click, dragged)
}

/// How the session's last test run went, from its operations snapshot.
fn test_tag<'a>(app: &App, look: &Look, pane: &Pane) -> Option<Element<'a, Msg>> {
    let session = pane.agent_session.as_deref()?;
    let snapshot = app
        .ops
        .snapshots
        .iter()
        .find(|snapshot| snapshot.session_id == session)?;
    let (_, ok, _) = snapshot.latest_check.as_ref().filter(|c| c.0 == "test")?;
    let (tone, words) = if *ok {
        (ui::Tone::Done, "Tests passed")
    } else {
        (ui::Tone::Error, "Tests failed")
    };
    Some(ui::chip(look, tone, words).size(ui::ChipSize::Sm).into())
}

/// What a card's first line takes besides the name: the mark, the gaps and the time.
fn head_used(time: &str) -> f32 {
    ui::tokens::ICON_XL + 2.0 * ui::tokens::SP2 + ui::text_width(time, Role::Caption, None)
}

fn head<'a>(
    app: &'a App,
    look: &Look,
    lane: Lane,
    session: &Session,
    pane: &'a Pane,
    time: String,
    room: f32,
) -> Element<'a, Msg> {
    let used = head_used(&time);
    let title = ui::fit_width(
        &session.title,
        (room - used).max(24.0),
        Role::CardTitle,
        None,
    );
    let ink = if lane == Lane::Needs {
        Ink::Needs
    } else {
        Ink::Text
    };
    row![
        crate::view::pane_head::mark_box(look, app, pane.kind),
        ui::line(look, Role::CardTitle, ink, title),
        Space::new().width(Length::Fill),
        ui::line(look, Role::Caption, Ink::Text3, time),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn todo<'a>(app: &App, look: &Look, pane: &Pane, room: f32) -> Option<Element<'a, Msg>> {
    let todo = app
        .todo_feed
        .get(&pane.snapshot.session)
        .filter(|todo| todo.total > 0)?;
    let words = if todo.done >= todo.total {
        format!("All {} steps done", todo.total)
    } else {
        todo.current.clone()
    };
    let count = format!("{}/{}", todo.done, todo.total);
    let space = room - ui::text_width(&count, Role::Caption, None) - ui::tokens::SP2;
    let words = ui::fit_width(&words, space, Role::Secondary, None);
    let share = todo.done as f32 / todo.total as f32;
    Some(
        column![
            row![
                ui::line(look, Role::Secondary, Ink::Text2, words),
                Space::new().width(Length::Fill),
                ui::line(look, Role::Caption, Ink::Text3, count),
            ],
            ui::bar(look, Some(share), BarSize::Sm, Level::Normal, false),
        ]
        .spacing(ui::tokens::SP1)
        .into(),
    )
}

/// The last `count` written lines of the terminal, each cut to the card.
fn tail(pane: &Pane, room: f32, count: usize) -> String {
    let mut last: Vec<String> = pane
        .snapshot
        .lines
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(count)
        .map(|l| {
            let read = pane.display_line(l);
            ui::fit_width(
                read.trim(),
                room - 2.0 * ui::tokens::SP2,
                Role::MonoSm,
                None,
            )
        })
        .collect();
    last.reverse();
    last.join("\n")
}

fn action<'a>(look: &Look, kind: Kind, label: &'static str, press: Msg) -> Element<'a, Msg> {
    ui::btn(look, kind, label)
        .size(ui::Size::Xs)
        .on_press(press)
        .into()
}

fn needs<'a>(
    look: &Look,
    pane: &'a Pane,
    session: &Session,
    body: Column<'a, Msg>,
    room: f32,
) -> Column<'a, Msg> {
    let inside = room - 2.0 * ui::tokens::SP2;
    let prompt = crate::mini::permission_prompt(pane);
    let question = prompt.as_deref().map_or_else(
        || "Waiting for your permission".to_string(),
        |tail| {
            // Beside Allow stands the command itself, never a cut end of the screen.
            if crate::home_needs::shows_all(tail)
                || dawsha_status::prompt::command_box(tail).is_some()
            {
                return crate::home_needs::card_ask(tail);
            }
            let lines: Vec<&str> = tail
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            let from = lines.len().saturating_sub(4);
            lines[from..]
                .iter()
                .map(|l| ui::fit_width(l, inside, Role::MonoSm, None))
                .collect::<Vec<_>>()
                .join("\n")
        },
    );
    let mut actions = row![].spacing(ui::tokens::SP2);
    if let Some(prompt) = prompt {
        let answer = |yes: bool| {
            Msg::NotifyActivated(Activation {
                session: session.id,
                answer: Some(yes),
                prompt: Some(prompt.clone()),
            })
        };
        let allow = ui::btn(look, Kind::Primary, "Allow")
            .consent((session.id, prompt.as_str()))
            .size(ui::Size::Xs)
            .on_press(answer(true));
        actions = actions
            .push(crate::home_needs::shows_all(&prompt).then_some(allow))
            .push(action(look, Kind::Default, "Deny", answer(false)));
    }
    let open = send(SessionsMsg::Click(session.id));
    actions = actions.push(action(look, Kind::Ghost, "Open", open));
    body.push(ui::sessions::card_well(look, question))
        .push(actions.wrap())
}

fn done<'a>(
    app: &'a App,
    look: &Look,
    pane: &'a Pane,
    session: &Session,
    mut body: Column<'a, Msg>,
) -> Column<'a, Msg> {
    let mut actions = row![].spacing(ui::tokens::SP2);
    if let Some(PaneGitStatus::Ready(status)) = super::panel::status(app, pane) {
        let files = &status.info.files;
        if !files.is_empty() {
            let added: u64 = files.iter().filter_map(|f| f.added).sum();
            let removed: u64 = files.iter().filter_map(|f| f.removed).sum();
            let count = format!("+{added} -{removed} · {} files", files.len());
            body = body.push(ui::line(look, Role::MonoSm, Ink::Text2, count));
            let changes = send(SessionsMsg::Changes(session.id));
            actions = actions.push(action(look, Kind::Default, "Changes", changes));
        }
    }
    let review = send(SessionsMsg::Review(session.id));
    actions = actions.push(action(look, Kind::Ghost, "Mark reviewed", review));
    body.push(actions.wrap())
}
