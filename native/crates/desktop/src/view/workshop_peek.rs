//! The card of a worker: its own terminal. Whoever stands near reads the end of it; opened, it is the live one, and
//! the person types into it.

use super::terminal::sized_line;
use super::workshop_review;
use crate::app::workshop::{screen as screen_of, WorkshopMsg};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::pane::Kind as Agent;
use crate::theme::Palette;
use crate::ui::chip::Tone;
use crate::ui::tokens::{SP2, SP3};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use crate::workshop::{Helper, Room, StageMsg, Who, Worker};
use dawsha_core::message::HistoryRow;
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, opaque, row, Column};
use iced::{Element, Length, Padding};

/// The card of who stands near, and of a helper.
pub(super) const GLANCE: f32 = 520.0;
const GLANCE_HIGH: f32 = 250.0;
const LINES: usize = 24;
/// What the mark, the state and the buttons take from the width of a heading.
const BESIDE_NAME: f32 = 330.0;

fn send(message: WorkshopMsg) -> Msg {
    Msg::Workshop(message)
}

/// How a worker does, in words and in the colour its state has everywhere.
pub(super) fn doing(worker: &Worker) -> (&'static str, Tone) {
    match worker.state {
        _ if worker.limited => ("Waits for its limit", Tone::Muted),
        State::Needs => ("Needs you", Tone::Needs),
        State::Working => ("Working", Tone::Working),
        State::Done => ("Finished", Tone::Done),
        State::Idle | State::Exited => ("Resting", Tone::Muted),
    }
}

/// The bar over a terminal: whose it is, how it does, and what stands at its end.
fn bar<'a>(
    app: &App,
    look: &Look,
    kind: Agent,
    (name, model): (&str, Option<&str>),
    (words, tone): (&'static str, Tone),
    end: Option<Element<'a, Msg>>,
    wide: f32,
) -> Element<'a, Msg> {
    let model_width = model.map_or(0.0, |model| {
        ui::text_width(model, Role::Secondary, None) + SP2
    });
    let name = ui::fit_width(
        name,
        wide - BESIDE_NAME - model_width,
        Role::CardTitle,
        None,
    );
    let name = ui::line(look, Role::CardTitle, Ink::Text, name);
    let mut line = row![
        super::pane_head::mark_box(look, app, kind),
        container(name).width(Length::Fill),
    ];
    if let Some(model) = model {
        line = line.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            model.to_owned(),
        ));
    }
    line = line
        .push(ui::chip(look, tone, words))
        .push(end)
        .spacing(SP2)
        .align_y(Vertical::Center);
    container(line)
        .height(crate::app::workshop::BAR)
        .padding(Padding::from([0.0, SP3]))
        .align_y(Vertical::Center)
        .into()
}

fn close<'a>(look: &Look, tip: &'static str) -> Element<'a, Msg> {
    let close = send(WorkshopMsg::Stage(StageMsg::Pick(None)));
    ui::icon_btn(look, icons::CLOSE, tip, IconSize::Sm, false, Some(close))
}

/// The rows as a terminal of this width prints them.
pub(super) fn printed<'a>(
    app: &App,
    look: &Look,
    kind: Agent,
    rows: &[HistoryRow],
    foot: &'static str,
) -> Element<'a, Msg> {
    let (size, _, _) = Role::MonoSm.metrics();
    let rows = rows.iter().map(|row| {
        let row = std::slice::from_ref(row);
        sized_line(app, row, kind, look.p, (size, Wrapping::WordOrGlyph))
    });
    let rows = Column::with_children(rows).width(Length::Fill);
    let rows = container(ui::scroll_talk(look, rows)).height(GLANCE_HIGH);
    let foot = ui::line(look, Role::Secondary, Ink::Text3, foot);
    column![rows, foot].spacing(SP2).padding(SP3).into()
}

/// The end of the terminal of who stands near.
fn glance<'a>(app: &App, look: &Look, worker: &Worker) -> Element<'a, Msg> {
    let head = bar(
        app,
        look,
        worker.kind,
        (&worker.name, worker.model.as_deref()),
        doing(worker),
        None,
        GLANCE,
    );
    let (kind, rows) = screen_of(app, worker.id, LINES);
    let foot = match worker.state {
        State::Needs => "E  Open and answer",
        _ => "E  Open and type",
    };
    let body = printed(app, look, kind, &rows, foot);
    ui::sessions::terminal_window(look, column![head, ui::seam(look), body], GLANCE)
}

/// The live terminal itself, at the size of the card.
fn live<'a>(
    app: &'a App,
    look: &Look,
    worker: &Worker,
    rooms: &[Room],
    p: Palette,
) -> Option<Element<'a, Msg>> {
    let index = app.workshop_pane()?;
    let pane = app.panes.get(index)?;
    let (wide, high) = app.workshop_card();
    let open = ui::btn(look, Kind::Ghost, "Open session")
        .size(ui::Size::Sm)
        .on_press(send(WorkshopMsg::Open(worker.id)));
    // In a review the row under the terminal leads on and back.
    let review = app.workshop.review.is_some();
    let end = row![open]
        .push((!review).then(|| close(look, "Close (Shift+Esc)")))
        .spacing(SP2)
        .align_y(Vertical::Center);
    let head = bar(
        app,
        look,
        worker.kind,
        (&worker.name, worker.model.as_deref()),
        doing(worker),
        Some(end.into()),
        wide,
    );
    let body = container(super::pane_terminal(app, pane, index, p));
    let body = body.height(high).clip(true);
    let about = review.then(|| workshop_review::about(app, look, worker, rooms));
    let card = column![head]
        .push(about)
        .push(ui::seam(look))
        .push(body)
        .push(workshop_review::foot(app, look));
    Some(ui::sessions::terminal_window(look, card, wide))
}

/// A helper has no terminal of its own: what its log says stands here as one would print it, and until that is read,
/// the things it did.
fn helper_card<'a>(
    app: &App,
    look: &Look,
    worker: &Worker,
    helper: &Helper,
    open: bool,
) -> Element<'a, Msg> {
    let state = ("Working", Tone::Working);
    let end = open.then(|| close(look, "Close (Esc)"));
    let head = bar(
        app,
        look,
        helper.kind,
        (&helper.name, helper.model.as_deref()),
        state,
        end,
        GLANCE,
    );
    let print = |text: &str| HistoryRow {
        text: format!("● {text}"),
        ..HistoryRow::default()
    };
    let mut plain: Vec<HistoryRow> = helper.recent.iter().map(|did| print(did)).collect();
    if plain.is_empty() {
        plain.push(print("Just started"));
    }
    let who = Who {
        session: worker.id,
        helper: Some(helper.key),
    };
    // A log holds its text in reading order, whatever its agent prints to a screen.
    let (kind, rows) = match app.helper_log.rows(who) {
        Some(rows) => (Agent::Shell, rows),
        None => (helper.kind, plain.as_slice()),
    };
    let foot = "Helpers take orders only from their lead.";
    let mut body = column![printed(app, look, kind, rows, foot)];
    if open {
        let lead = StageMsg::Pick(Some(Who::lead(worker.id)));
        let lead = ui::btn(look, Kind::Default, "Open the lead's terminal")
            .size(ui::Size::Md)
            .on_press(send(WorkshopMsg::Stage(lead)));
        body = body.push(container(lead).padding(Padding::from(SP3).top(0.0)));
    }
    ui::sessions::terminal_window(look, column![head, ui::seam(look), body], GLANCE)
}

/// The card of whoever was chosen, else of whoever stands before the person.
pub(super) fn shown<'a>(app: &'a App, look: &Look, rooms: &[Room]) -> Option<Element<'a, Msg>> {
    let find = |who: Who| {
        let mut workers = rooms.iter().flat_map(|room| &room.desks);
        let worker = workers.find(|worker| worker.id == who.session)?;
        let Some(key) = who.helper else {
            return Some((worker, None));
        };
        let helper = worker.helpers.iter().find(|helper| helper.key == key)?;
        Some((worker, Some(helper)))
    };
    let state = &app.workshop;
    let picked = state.picked.and_then(find).map(|found| (found, true));
    let seated = |who: Who| find(who).is_some();
    let lead = state.picked.filter(|who| who.helper.is_none());
    if lead.is_some_and(|who| !seated(who)) {
        let worker = crate::app::workshop::chosen(app)?;
        return live(app, look, &worker, rooms, look.p).map(opaque);
    }
    let near = state.near.filter(|_| state.walking).and_then(find);
    let ((worker, helper), open) = picked.or(near.map(|found| (found, false)))?;
    let card = match helper {
        Some(helper) => helper_card(app, look, worker, helper, open),
        None if open => live(app, look, worker, rooms, look.p)?,
        None => glance(app, look, worker),
    };
    // A press on the card is not one on the room behind it.
    Some(if open { opaque(card) } else { card })
}
