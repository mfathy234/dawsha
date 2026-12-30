//! The flat Workshop: the same rooms from above as a plain page, and beside them the place that was pressed. Nothing
//! here is drawn in 3D or moves on its own.

use super::home_marks::agent_mark;
use super::workshop_peek::{doing, printed};
use crate::app::workshop::{building, screen, WorkshopMsg};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::theme::Palette;
use crate::ui::chip::Tone;
use crate::ui::desk::{desk, Sitter};
use crate::ui::tokens::{R_CONTROL, SP1, SP2, SP3, SP4};
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::workshop::{Helper, Room, Who, Worker};
use dawsha_core::message::HistoryRow;
use dawsha_orchestrator::factory::Role as Part;
use dawsha_orchestrator::{Run, TaskState};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, space, Column, Row};
use iced::{Color, Element, Length, Padding};

/// The panel beside the rooms, and the least width the rooms keep next to it.
const PANEL: f32 = 360.0;
const BESIDE: f32 = 420.0;
/// From this width the rooms stand two in a row.
const TWO: f32 = 600.0;
/// Places in one row of a room.
const SEATS: usize = 2;
const LINES: usize = 24;

fn seat_pressed(who: Who) -> Msg {
    Msg::Workshop(WorkshopMsg::Seat(who))
}

fn word(worker: &Worker) -> (String, Ink) {
    let (words, tone) = doing(worker);
    let ink = match tone {
        Tone::Needs => Ink::Needs,
        Tone::Working => Ink::Working,
        Tone::Done => Ink::Done,
        _ => Ink::Text3,
    };
    (words.to_lowercase(), ink)
}

fn screen_color(look: &Look, worker: &Worker) -> Color {
    match worker.state {
        _ if worker.limited => look.p.text3,
        State::Needs => look.p.needs,
        State::Working => look.p.working,
        State::Done => look.p.done,
        State::Idle | State::Exited => look.p.text3,
    }
}

/// Who has nothing to do is away in the tea corner.
fn away(worker: &Worker) -> bool {
    !worker.limited && worker.rests()
}

fn tasks<'a>(look: &Look, worker: &Worker, wide: f32) -> Element<'a, Msg> {
    let (done, total) = (worker.done.min(worker.total), worker.total);
    if total == 0 {
        return ui::line(look, Role::Secondary, Ink::Text3, "No tasks").into();
    }
    let meter = ui::meter(look, done as f32 / total as f32, look.p.accent, wide);
    let word = if total == 1 { "task" } else { "tasks" };
    let count = format!("{done} of {total} {word}");
    column![meter, ui::line(look, Role::Secondary, Ink::Text2, count)]
        .spacing(SP1)
        .into()
}

/// A pressable patch of a room.
fn pressable<'a>(
    look: &Look,
    content: impl Into<Element<'a, Msg>>,
    chosen: bool,
    (place, who): (&'static str, Who),
) -> ui::press::Press<'a, Msg> {
    let fill = if chosen { look.accent_soft } else { look.p.bg };
    ui::press::press(content)
        .padding(SP2)
        .ring(R_CONTROL)
        .key((place, who.session))
        .on_press(seat_pressed(who))
        .filled(Some(fill), look.hover, look.p.text, R_CONTROL)
}

fn seat<'a>(app: &App, look: &Look, worker: &Worker, chosen: bool, wide: f32) -> Element<'a, Msg> {
    let inner = wide - SP2 * 2.0;
    let sitter = (!away(worker)).then(|| Sitter {
        mark: agent_mark(look, worker.kind, app.settings.theme),
        needs: worker.state == State::Needs && !worker.limited,
    });
    let desk = desk(
        look,
        screen_color(look, worker),
        sitter,
        worker.helpers.len(),
    );
    let name = ui::fit_width(&worker.name, inner, Role::CardTitle, None);
    let (mut state, ink) = word(worker);
    if let Some(team) = worker.team() {
        state = format!("{state}, {team}");
    }
    let body = column![
        desk,
        ui::line(look, Role::CardTitle, Ink::Text, name),
        ui::tc(look, Role::Secondary, ink, state).wrapping(Wrapping::WordOrGlyph),
        tasks(look, worker, inner),
    ]
    .spacing(SP1)
    .width(Length::Fill);
    pressable(look, body, chosen, ("flat-seat", Who::lead(worker.id)))
        .width(Length::Fill)
        .into()
}

/// The heading of a project's room: its icon and name.
fn sign<'a>(app: &App, look: &Look, room: &Room, wide: f32) -> Element<'a, Msg> {
    let projects = crate::app::sidebar::projects(app);
    let face = projects
        .iter()
        .find(|project| project.name == room.name)
        .map(|project| super::face_of(app, project));
    let name = ui::fit_width(&room.name, wide - 40.0, Role::CardTitle, None);
    row![]
        .push(face.map(|face| ui::project_face(look, &face, 20.0, 1.0)))
        .push(ui::line(look, Role::CardTitle, Ink::Text, name))
        .spacing(SP2)
        .align_y(Vertical::Center)
        .into()
}

/// One project's room with the places of all its sessions.
fn room_card<'a>(
    app: &App,
    look: &Look,
    rooms: &[&Room],
    shown: Option<Who>,
    wide: f32,
) -> Element<'a, Msg> {
    let inner = wide - SP4 * 2.0;
    let each = (inner - SP2) / SEATS as f32;
    let desks: Vec<&Worker> = rooms.iter().flat_map(|room| &room.desks).collect();
    let mut card = column![].push(rooms.first().map(|room| sign(app, look, room, inner)));
    for pair in desks.chunks(SEATS) {
        let mut line = Row::new().spacing(SP2);
        for worker in pair {
            let chosen = shown.is_some_and(|who| who.session == worker.id);
            line = line.push(seat(app, look, worker, chosen, each));
        }
        for _ in pair.len()..SEATS {
            line = line.push(space::horizontal());
        }
        card = card.push(line);
    }
    ui::card(look, card.spacing(SP2)).width(Length::Fill).into()
}

fn tea_corner<'a>(app: &App, look: &Look, rooms: &[Room]) -> Option<Element<'a, Msg>> {
    let resting = rooms
        .iter()
        .flat_map(|room| &room.desks)
        .filter(|w| away(w));
    let chips: Vec<Element<'a, Msg>> = resting
        .map(|worker| {
            let name = ui::fit_width(&worker.name, 140.0, Role::Secondary, None);
            let body = row![
                agent_mark(look, worker.kind, app.settings.theme),
                ui::line(look, Role::Secondary, Ink::Text, name)
            ]
            .spacing(SP2)
            .align_y(Vertical::Center);
            pressable(look, body, false, ("flat-tea", Who::lead(worker.id))).into()
        })
        .collect();
    if chips.is_empty() {
        return None;
    }
    let card = column![
        ui::line(look, Role::CardTitle, Ink::Text, "Tea corner"),
        Row::with_children(chips).spacing(SP2).wrap()
    ]
    .spacing(SP2);
    Some(ui::card(look, card).width(Length::Fill).into())
}

/// An open Orchestrator run: how many of its tasks wait, work, are checked and are done.
fn run_card<'a>(look: &Look, run: &Run, wide: f32) -> Element<'a, Msg> {
    let [mut waiting, mut working, mut checking, mut done] = [0usize; 4];
    for task in run.tasks.iter().filter(|task| task.role == Part::Build) {
        match task.state {
            TaskState::Working => working += 1,
            TaskState::Checking => checking += 1,
            TaskState::Done => done += 1,
            TaskState::Stopped => {}
            _ => waiting += 1,
        }
    }
    let counts = [
        (waiting, "Waiting"),
        (working, "Working"),
        (checking, "Checking"),
        (done, "Done"),
    ];
    let counts = counts.map(|(count, name)| {
        let one = column![
            ui::line(look, Role::CardTitle, Ink::Text, count.to_string()),
            ui::line(look, Role::Secondary, Ink::Text2, name)
        ];
        Element::<Msg>::from(one.width(Length::Fill))
    });
    let title = format!("Plan: {}", run.goal.lines().next().unwrap_or_default());
    let title = ui::fit_width(&title, wide - SP4 * 2.0, Role::CardTitle, None);
    let card = column![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        Row::with_children(counts).spacing(SP2)
    ]
    .spacing(SP2);
    ui::card(look, card).width(Length::Fill).into()
}

/// The rooms in rows of one or two cards.
fn grid<'a>(
    app: &App,
    look: &Look,
    rooms: &[Room],
    shown: Option<Who>,
    wide: f32,
) -> Element<'a, Msg> {
    let across = if wide >= TWO { 2 } else { 1 };
    let each = (wide - SP3 * (across - 1) as f32) / across as f32;
    // A project with more sessions than a room holds has one card here.
    let mut projects: Vec<Vec<&Room>> = Vec::new();
    for room in rooms {
        match projects.last_mut() {
            Some(held)
                if held
                    .iter()
                    .any(|one| one.name == room.name && one.sign == room.sign) =>
            {
                held.push(room)
            }
            _ => projects.push(vec![room]),
        }
    }
    let mut cards: Vec<Element<'a, Msg>> = projects
        .iter()
        .map(|held| room_card(app, look, held, shown, each))
        .collect();
    let runs = app.orch_runs().iter().filter(|run| run.is_open());
    cards.extend(runs.map(|run| run_card(look, run, each)));
    cards.extend(tea_corner(app, look, rooms));
    let mut cards = cards.into_iter();
    let mut page = Column::new().spacing(SP3);
    loop {
        let line: Vec<_> = cards.by_ref().take(across).collect();
        if line.is_empty() {
            return page.into();
        }
        let short = across - line.len();
        let mut line = Row::with_children(line).spacing(SP3);
        for _ in 0..short {
            line = line.push(space::horizontal());
        }
        page = page.push(line);
    }
}

fn find(rooms: &[Room], who: Who) -> Option<(&Room, &Worker, Option<&Helper>)> {
    let room = rooms
        .iter()
        .find(|room| room.desks.iter().any(|one| one.id == who.session))?;
    let worker = room.desks.iter().find(|one| one.id == who.session)?;
    let helper = match who.helper {
        Some(key) => Some(worker.helpers.iter().find(|one| one.key == key)?),
        None => None,
    };
    Some((room, worker, helper))
}

/// Whom the panel is about: the pressed one, else whoever needs the person, else the first.
fn on_panel(app: &App, rooms: &[Room]) -> Option<Who> {
    let pressed = app.workshop.seat.filter(|who| find(rooms, *who).is_some());
    let workers = || rooms.iter().flat_map(|room| &room.desks);
    pressed.or_else(|| {
        let needs = workers().find(|w| w.state == State::Needs && !w.limited);
        needs.or_else(|| workers().next()).map(|w| Who::lead(w.id))
    })
}

fn open<'a>(look: &Look, label: &'static str, session: u64) -> Element<'a, Msg> {
    ui::btn(look, Kind::Ghost, label)
        .size(ui::Size::Xs)
        .on_press(Msg::Workshop(WorkshopMsg::Open(session)))
        .into()
}

/// A helper: what its log says, else the things it did.
fn helper_panel<'a>(app: &App, look: &Look, worker: &Worker, helper: &Helper) -> Element<'a, Msg> {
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
        Some(rows) => (crate::pane::Kind::Shell, rows),
        None => (helper.kind, plain.as_slice()),
    };
    let lead = format!("A helper of {}, working", worker.name);
    let back = ui::btn(look, Kind::Default, "Back to the lead")
        .size(ui::Size::Xs)
        .on_press(seat_pressed(Who::lead(worker.id)));
    let body = column![
        ui::tc(look, Role::CardTitle, Ink::Text, helper.name.clone())
            .wrapping(Wrapping::WordOrGlyph),
        ui::tc(look, Role::Secondary, Ink::Text2, lead).wrapping(Wrapping::WordOrGlyph),
        printed(
            app,
            look,
            kind,
            rows,
            "Helpers take orders only from their lead."
        ),
        row![back, open(look, "Open the lead's terminal", worker.id)]
            .spacing(SP2)
            .wrap(),
    ]
    .spacing(SP2);
    ui::card(look, body).width(Length::Fill).into()
}

/// What a session needs: the question with Allow and Deny, else only the way to its terminal.
fn needs<'a>(app: &App, look: &Look, worker: &Worker) -> Element<'a, Msg> {
    let session = worker.id;
    let asks = worker.state == State::Needs && !worker.limited;
    let mut panes = app.panes.iter();
    let pane = panes.find(|pane| pane.snapshot.session.0 == session);
    let prompt = pane
        .filter(|_| asks)
        .and_then(crate::mini::permission_prompt);
    let Some(prompt) = prompt else {
        let note = asks.then(|| {
            let words = "It waits for your answer. Open the session to reply.";
            ui::tc(look, Role::Secondary, Ink::Needs, words).wrapping(Wrapping::Word)
        });
        let button = open(look, "Open the session", session);
        return column![].push(note).push(button).spacing(SP2).into();
    };
    // Beside Allow stands the command itself; a cut one is told as cut, and the screen above shows the rest.
    let whole = crate::home_needs::shows_all(&prompt)
        || dawsha_status::prompt::command_box(&prompt).is_some();
    let question = whole.then(|| crate::home_needs::card_ask(&prompt));
    let actions = super::mini_rows::answers(look, session, prompt)
        .push(open(look, "Open", session))
        .wrap();
    column![]
        .push(question.map(|words| ui::sessions::card_well(look, words)))
        .push(actions)
        .spacing(SP2)
        .into()
}

fn lead_panel<'a>(app: &App, look: &Look, room: &Room, worker: &Worker) -> Element<'a, Msg> {
    let (state, ink) = word(worker);
    let about = format!("{} in {}, {state}", worker.kind.label(), room.name);
    let mut body = column![
        ui::tc(look, Role::CardTitle, Ink::Text, worker.name.clone())
            .wrapping(Wrapping::WordOrGlyph),
        ui::tc(look, Role::Secondary, ink, about).wrapping(Wrapping::WordOrGlyph),
        tasks(look, worker, PANEL - SP4 * 2.0),
    ]
    .spacing(SP2);
    let helpers: Vec<Element<'a, Msg>> = worker
        .helpers
        .iter()
        .map(|helper| {
            let who = Who {
                session: worker.id,
                helper: Some(helper.key),
            };
            let name = ui::fit_width(&helper.name, 220.0, Role::Secondary, None);
            ui::btn(look, Kind::Default, name)
                .size(ui::Size::Xs)
                .on_press(seat_pressed(who))
                .into()
        })
        .collect();
    if !helpers.is_empty() {
        body = body.push(Row::with_children(helpers).spacing(SP2).wrap());
    }
    let (kind, rows) = screen(app, worker.id, LINES);
    body = body
        .push(printed(app, look, kind, &rows, "The end of its terminal."))
        .push(needs(app, look, worker));
    ui::card(look, body).width(Length::Fill).into()
}

fn panel<'a>(app: &App, look: &Look, rooms: &[Room], shown: Who) -> Option<Element<'a, Msg>> {
    let (room, worker, helper) = find(rooms, shown)?;
    Some(match helper {
        Some(helper) => helper_panel(app, look, worker, helper),
        None => lead_panel(app, look, room, worker),
    })
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (rooms, left) = building(app);
    let head = super::workshop::head(app, &look, &rooms, left);
    let note = app.workshop.no_card.then(|| {
        let words = "This PC cannot draw the 3D view, so this is the flat one.";
        let words = ui::tc(&look, Role::Secondary, Ink::Text2, words).wrapping(Wrapping::Word);
        container(words).padding(Padding::from([0.0, SP2]))
    });
    let wide = app.grid_area().w - SP2 * 4.0;
    let shown = on_panel(app, &rooms);
    let beside = shown.and_then(|who| panel(app, &look, &rooms, who));
    let body: Element<'_, Msg> = if rooms.is_empty() {
        let runs = app.orch_runs().iter().filter(|run| run.is_open());
        let runs = runs.map(|run| run_card(&look, run, wide));
        let page = column![super::workshop::nobody(&look)]
            .extend(runs)
            .spacing(SP3);
        ui::scroll(&look, page)
    } else if wide >= PANEL + SP3 + BESIDE {
        let grid = grid(app, &look, &rooms, shown, wide - PANEL - SP3);
        let side = container(ui::scroll(&look, column![].push(beside))).width(PANEL);
        row![ui::scroll(&look, grid), side].spacing(SP3).into()
    } else {
        let grid = grid(app, &look, &rooms, shown, wide);
        ui::scroll(&look, column![].push(beside).push(grid).spacing(SP3))
    };
    column![head]
        .push(note)
        .push(container(body).padding(Padding::from([0.0, SP2])))
        .padding(SP2)
        .spacing(SP2)
        .height(Length::Fill)
        .into()
}
