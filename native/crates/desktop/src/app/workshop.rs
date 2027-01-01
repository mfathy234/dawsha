//! The Workshop page: who works in which room now, whom the person chose and whether they walk inside. In 3D a question
//! an agent asks is answered in its session; the flat page also has Allow and Deny.

use super::sessions::SessionsMsg;
use super::{change_settings, sidebar, App, Layout, Msg};
use crate::frame::model::{monogram, project_color, sort_projects, State};
use crate::frame::project::{Project, Sort};
use crate::pane::{Kind, Pane};
use crate::ui::project_icon::Content;
use crate::view::workshop_review::{ABOUT, FOOT};
use crate::workshop::facts::{rooms, Room, Who, Worker};
use crate::workshop::sign::Sign;
use crate::workshop::{Decor, Light, Mode, Review, Scenery, StageMsg};
use dawsha_core::message::HistoryRow;
use iced::keyboard::{self, Key};
use iced::Task;
use std::sync::Arc;

/// What the page remembers while it is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkshopState {
    pub walking: bool,
    pub picked: Option<Who>,
    /// Who stands before the person, inside.
    pub near: Option<Who>,
    /// Whom the flat page shows beside its rooms.
    pub seat: Option<Who>,
    /// The 3D view cannot be drawn on this PC.
    pub no_card: bool,
    pub resets: u32,
    /// Who is called into the person's office. Only for show: no session is told.
    pub review: Option<Review>,
    /// Whether the keys go to the agent whose turn it is. Until the person asks for that they turn to the next one, so
    /// no Enter answers a question by chance.
    pub typing: bool,
    /// A key of the walk may still be held from before the terminal opened; its repeats are not for the agent.
    held: bool,
    /// The run whose plan the panel beside the picture shows; the first one when none was chosen.
    pub plan: Option<u64>,
    /// Where the person last asked to stand in a planning room: the run, and whether close to its board. `stands`
    /// goes up with each press.
    pub stand: Option<(u64, bool)>,
    pub stands: u32,
    /// The page the person turned the board of their office to; None shows the first that has something.
    pub page: Option<crate::workshop::slate::Page>,
}

/// The bar over the terminal of a card.
pub const BAR: f32 = 44.0;
/// The margins of the card and the heading of the page.
const AROUND: (f32, f32) = (48.0, 100.0);
const WIDEST: f32 = 900.0;
const HIGHEST: f32 = 620.0;
/// The same in a review, where the others stay in view.
const REVIEW_WIDE: (f32, f32) = (520.0, 680.0);
const REVIEW_HIGH: f32 = 420.0;

impl App {
    /// The pane whose live terminal the card shows. Only while it does may keys go there, and they go to the focused
    /// pane: a card of any other is not shown.
    pub fn workshop_pane(&self) -> Option<usize> {
        self.chosen_pane().filter(|&index| index == self.focused)
    }

    fn chosen_pane(&self) -> Option<usize> {
        if self.layout != Layout::Workshop {
            return None;
        }
        let who = self.workshop.picked.filter(|who| who.helper.is_none())?;
        let mine = |pane: &Pane| pane.snapshot.session.0 == who.session && !pane.ended();
        let index = self.panes.iter().position(mine)?;
        self.awake(index).then_some(index)
    }

    /// How wide the card is, and how high the terminal in it.
    pub fn workshop_card(&self) -> (f32, f32) {
        let area = self.grid_area();
        if self.workshop.review.is_some() {
            let wide = (area.w * 0.42).clamp(REVIEW_WIDE.0, REVIEW_WIDE.1);
            let high = (area.h - AROUND.1 - BAR - ABOUT - FOOT).clamp(160.0, REVIEW_HIGH);
            return (wide.min(area.w - AROUND.0), high);
        }
        let wide = (area.w * 0.62).clamp(560.0, WIDEST);
        let high = (area.h - AROUND.1 - BAR).clamp(200.0, HIGHEST);
        (wide.min(area.w - AROUND.0), high)
    }

    /// The same as the rectangle of a pane, whose heading comes off its height.
    pub(super) fn workshop_rect(&self) -> crate::layout::Rect {
        let (w, high) = self.workshop_card();
        crate::layout::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h: high + crate::theme::PANE_HEADER,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkshopMsg {
    Stage(StageMsg),
    /// Goes inside, or leaves.
    Walk(bool),
    /// Back to the first view.
    Reset,
    /// Shows the session in its terminal.
    Open(u64),
    /// A place pressed on the flat page.
    Seat(Who),
    /// How the page looks, what stands round the building and the hour: kept in the settings.
    View(Mode),
    Decor(Decor),
    Scenery(Scenery),
    Light(Light),
    /// Shows the plan of this run in the panel.
    Plan(u64),
    /// Stands in the planning room of this run: before its board, or where the whole room is in view.
    Stand(u64, bool),
}

fn worker(app: &App, session: &crate::frame::model::Session, pane: &Pane) -> Worker {
    let id = pane.snapshot.session;
    let steps = app.todo_feed.get(&id);
    let state = match &app.workshop.review {
        Some(review) => review.state(session.id, session.state),
        None => session.state,
    };
    Worker {
        id: session.id,
        name: session.title.clone(),
        model: crate::workshop::facts::readable_model(
            crate::app::live_info::model_name(app, pane).as_deref(),
        ),
        kind: pane.kind,
        state,
        limited: super::limit_switch::is_limited(app, id),
        notes: app.notes_by.get(&id).copied().unwrap_or(0),
        kept: app.pr_watch.typed.contains(&id)
            || app.workshop.picked == Some(Who::lead(session.id)),
        done: steps.map_or(0, |steps| steps.done),
        total: steps.map_or(0, |steps| steps.total),
        helpers: super::news::at_work(app, session.id),
    }
}

/// The worker whose terminal is open, also when newer sessions took its desk.
pub fn chosen(app: &App) -> Option<Worker> {
    let index = app.workshop_pane()?;
    let sessions = sidebar::sessions(app);
    let session = sessions.iter().find(|session| session.pane == index)?;
    Some(worker(app, session, app.panes.get(index)?))
}

/// The sign of a project's room: its picture, or its letters on its colour.
pub(crate) fn sign_of(app: &App, project: &Project) -> Arc<Sign> {
    let face = crate::view::face_of(app, project);
    match face.content {
        Content::Picture(picture) => picture.sign,
        Content::Letters(letters) => Arc::new(Sign::letters(&letters, face.color)),
        Content::Symbol(_) => Arc::new(Sign::letters(&monogram(&project.name), face.color)),
    }
}

/// The rooms with their workers, and how many sessions found no desk. Terminals without an agent have none.
pub fn building(app: &App) -> (Vec<Room>, usize) {
    let (held, _) = held(app, app.settings.sidebar.sort);
    rooms(held)
}

/// The rooms of the flat page: one for each project with somebody in it, with all of them, and its project. They keep
/// their places, so an order by last use is left aside.
pub fn everyone(app: &App) -> (Vec<Room>, Vec<Project>) {
    let sort = match app.settings.sidebar.sort {
        Sort::Recent => Sort::Manual,
        sort => sort,
    };
    let (held, projects) = held(app, sort);
    let both = held.into_iter().zip(projects);
    both.filter(|(room, _)| !room.desks.is_empty()).unzip()
}

/// Every project as a room with all who work for it, and the projects in the same order.
fn held(app: &App, sort: Sort) -> (Vec<Room>, Vec<Project>) {
    let sessions = sidebar::sessions(app);
    let projects = sort_projects(&sidebar::projects(app), sort, &sessions);
    let held = projects.iter().map(|project| {
        let mine = sessions.iter().filter(|s| s.project == project.id);
        let desks = mine.filter_map(|session| {
            let pane = app.panes.get(session.pane)?;
            let works = pane.kind != Kind::Shell && session.state != State::Exited;
            (works && app.awake(session.pane)).then(|| worker(app, session, pane))
        });
        Room {
            name: project.name.clone(),
            color: project_color(&project.name, project.color.as_deref()),
            sign: sign_of(app, project),
            desks: desks.collect(),
        }
    });
    let held = held.collect();
    (held, projects)
}

/// A line drawn across a wide terminal, as long as a card holds.
fn narrow(line: &str) -> String {
    const LONGEST: usize = 60;
    let drawn = |c: char| c == ' ' || ('\u{2500}'..='\u{257f}').contains(&c);
    if line.chars().count() > LONGEST && line.chars().all(drawn) {
        return line.chars().take(LONGEST).collect();
    }
    line.to_string()
}

/// The last rows on a session's screen in their colours.
pub fn screen(app: &App, session: u64, most: usize) -> (Kind, Vec<HistoryRow>) {
    let mut panes = app.panes.iter();
    let Some(pane) = panes.find(|pane| pane.snapshot.session.0 == session) else {
        return (Kind::Shell, Vec::new());
    };
    // Scrolled back, the colours held are those of the older rows.
    let styles = match pane.offset {
        0 => pane.snapshot.styles.as_slice(),
        _ => &[],
    };
    let lines = pane.live_lines();
    let end = lines.iter().rposition(|line| !line.trim().is_empty());
    let rows = &lines[..end.map_or(0, |at| at + 1)];
    let from = rows.len().saturating_sub(most);
    let row = |at: usize| HistoryRow {
        text: narrow(&lines[at]),
        runs: styles.get(at).cloned().unwrap_or_default(),
        ..HistoryRow::default()
    };
    (pane.kind, (from..rows.len()).map(row).collect())
}

/// Whether the page is the flat one: chosen, or because the 3D view cannot be drawn.
pub fn is_flat(app: &App) -> bool {
    app.settings.workshop.view == Mode::Flat || app.workshop.no_card
}

/// Leaving the page also leaves the walk.
pub(super) fn left(app: &mut App) {
    app.workshop = WorkshopState::default();
}

/// After every message: a page left by any way forgets its walk, and a terminal closes for good when another session
/// takes the keys, or when its own ends or sleeps. It would come back unasked, or show one agent and type to another.
pub(super) fn settle(app: &mut App) {
    if app.layout != Layout::Workshop {
        if app.workshop != WorkshopState::default() {
            left(app);
        }
        return;
    }
    // The flat page has no walk, no card with a terminal and nobody called in.
    if is_flat(app) {
        release(app);
        app.workshop.near = None;
        return;
    }
    app.workshop.seat = None;
    if app.workshop.review.is_some() {
        return keep(app);
    }
    let lead = app.workshop.picked.is_some_and(|who| who.helper.is_none());
    if lead && app.workshop_pane().is_none() {
        app.workshop.picked = None;
    }
}

/// The same while everybody is in the office: an agent that ended leaves the row, and when another session takes the
/// keys all go back.
fn keep(app: &mut App) {
    let open: Vec<u64> = (0..app.panes.len())
        .filter(|&at| !app.panes[at].ended() && app.awake(at))
        .map(|at| app.panes[at].snapshot.session.0)
        .collect();
    let Some(review) = &mut app.workshop.review else {
        return;
    };
    let was = review.now();
    review.keep(|id| open.contains(&id));
    let (now, left) = (review.now(), review.order.len());
    if left == 0 {
        release(app);
    } else if now != was {
        step_up(app);
    } else if now.is_some() && app.workshop_pane().is_none() {
        release(app);
    }
}

/// Calls everybody into the office.
fn call(app: &mut App) {
    let (rooms, _) = building(app);
    let Some(review) = Review::call(&rooms) else {
        return;
    };
    let state = &mut app.workshop;
    (state.walking, state.picked, state.typing) = (true, None, false);
    state.review = Some(review);
}

/// Sends everybody back to their desks and shows the building from outside.
fn release(app: &mut App) {
    let state = &mut app.workshop;
    (state.review, state.walking, state.picked) = (None, false, None);
    state.typing = false;
}

/// Opens the terminal of the one whose turn it is. The keys stay with the review.
fn step_up(app: &mut App) {
    let state = &mut app.workshop;
    let now = state.review.as_ref().and_then(Review::now);
    (state.picked, state.typing) = (now.map(Who::lead), false);
    opened(app);
}

/// What the person does while everybody is in the office.
fn review(app: &mut App, said: StageMsg) {
    let state = &mut app.workshop;
    let Some(review) = &mut state.review else {
        return;
    };
    let last = review.order.len().saturating_sub(1);
    let turn = match (said, review.turn) {
        (StageMsg::Leave, _) => return release(app),
        (StageMsg::Type, Some(_)) => {
            (state.typing, state.held) = (true, true);
            return;
        }
        (StageMsg::Gathered, None) => 0,
        (StageMsg::Turn(true), Some(at)) => (at + 1).min(last),
        (StageMsg::Turn(false), Some(at)) => at.saturating_sub(1),
        (StageMsg::Pick(Some(who)), Some(at)) => {
            let place = review.order.iter().position(|id| *id == who.session);
            place.unwrap_or(at)
        }
        _ => return,
    };
    if review.turn != Some(turn) {
        review.turn = Some(turn);
        step_up(app);
    }
}

/// A press on the terminal of the one whose turn it is: the keys go there now.
pub(super) fn pressed(app: &mut App, pane: usize) {
    if app.workshop.review.is_some() && app.workshop_pane() == Some(pane) {
        app.workshop.typing = true;
    }
}

pub(super) fn update(app: &mut App, message: WorkshopMsg) -> Task<Msg> {
    match message {
        WorkshopMsg::View(view) => change_settings(app, |s| s.workshop.view = view),
        WorkshopMsg::Seat(who) => app.workshop.seat = Some(who),
        WorkshopMsg::Decor(decor) => change_settings(app, |s| s.workshop.decor = decor),
        WorkshopMsg::Scenery(scenery) => change_settings(app, |s| s.workshop.scenery = scenery),
        WorkshopMsg::Light(light) => change_settings(app, |s| s.workshop.light = light),
        other => return walk(app, other),
    }
    Task::none()
}

fn walk(app: &mut App, message: WorkshopMsg) -> Task<Msg> {
    match message {
        WorkshopMsg::Stage(StageMsg::NoCard) => {
            app.workshop.no_card = true;
            return Task::none();
        }
        WorkshopMsg::Stage(StageMsg::Call) => {
            call(app);
            return Task::none();
        }
        WorkshopMsg::Stage(StageMsg::Page) => {
            let shown = super::workshop_slate::slate(app, &building(app).0).page;
            app.workshop.page = Some(shown.next());
            return Task::none();
        }
        WorkshopMsg::Stage(said) if app.workshop.review.is_some() => {
            review(app, said);
            return Task::none();
        }
        // Behind the desk of the office the person stays seated.
        WorkshopMsg::Stand(..) if app.workshop.review.is_some() => return Task::none(),
        _ => {}
    }
    let state = &mut app.workshop;
    match message {
        WorkshopMsg::Stage(StageMsg::Pick(picked)) => {
            (state.picked, state.held) = (picked, picked.is_some());
            opened(app);
        }
        WorkshopMsg::Stage(StageMsg::Near(near)) => state.near = near,
        WorkshopMsg::Stage(StageMsg::Leave) | WorkshopMsg::Walk(false) => {
            release(app);
        }
        WorkshopMsg::Walk(true) => (state.walking, state.picked) = (true, None),
        WorkshopMsg::Plan(run) => state.plan = Some(run),
        WorkshopMsg::Stand(run, close) => {
            (state.walking, state.picked) = (true, None);
            (state.stand, state.plan) = (Some((run, close)), Some(run));
            state.stands += 1;
        }
        WorkshopMsg::Reset => {
            state.resets += 1;
            release(app);
        }
        WorkshopMsg::Open(session) => {
            let at = |pane: &Pane| pane.snapshot.session.0 == session;
            let Some(index) = app.panes.iter().position(at) else {
                app.workshop.picked = None;
                return Task::none();
            };
            let shown = super::update(app, Msg::Sessions(SessionsMsg::Show));
            return Task::batch([shown, super::update(app, Msg::Focus(index))]);
        }
        WorkshopMsg::Stage(
            StageMsg::Call
            | StageMsg::Gathered
            | StageMsg::Turn(_)
            | StageMsg::Type
            | StageMsg::Page
            | StageMsg::NoCard,
        )
        | WorkshopMsg::View(_)
        | WorkshopMsg::Seat(_)
        | WorkshopMsg::Decor(_)
        | WorkshopMsg::Scenery(_)
        | WorkshopMsg::Light(_) => {}
    }
    Task::none()
}

/// Gives the terminal of the card its size and the keys, as a press on a pane does.
fn opened(app: &mut App) {
    let Some(index) = app.chosen_pane() else {
        return;
    };
    super::db::beside::release_keys(app);
    super::care::finish_rename(app, true);
    super::drawer::blur(app);
    app.gutters.focused = None;
    app.focused = index;
    super::resize_all(app);
}

/// The keys the card keeps from the terminal: Shift+Esc, which closes it, and what is still held from the walk.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> bool {
    let keyboard::Event::KeyPressed {
        key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return false;
    };
    if !types(app) || app.show_settings || app.dialog_open() {
        return false;
    }
    app.workshop.held &= repeat;
    let escape = matches!(key, Key::Named(keyboard::key::Named::Escape));
    if escape && modifiers.shift() {
        if app.workshop.review.is_some() {
            app.workshop.typing = false;
        } else {
            app.workshop.picked = None;
        }
        return true;
    }
    app.workshop.held
}

/// Whether the keys go to the terminal of the card.
pub(super) fn types(app: &App) -> bool {
    let free = app.workshop.review.is_none() || app.workshop.typing;
    free && app.workshop_pane().is_some()
}

/// Whether the page is the one on screen with nothing over it, so the keys are the walk's.
pub fn has_keys(app: &App) -> bool {
    let here = app.layout == Layout::Workshop && !types(app);
    here && !app.show_settings && !app.dialog_open()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::Message;
    use dawsha_core::snapshot::{Cursor, Snapshot};
    use iced::keyboard::{key::Named, Location, Modifiers};

    fn pane(session: u64) -> Pane {
        let snapshot = Snapshot {
            session: SessionId(session),
            seq: 1,
            generation: Default::default(),
            cols: 80,
            rows: 24,
            cursor: Cursor { row: 0, col: 0 },
            lines: vec![String::new(); 24],
            styles: Vec::new(),
        };
        Pane::new(snapshot, Kind::Claude)
    }

    fn press(app: &mut App, named: Named, modifiers: Modifiers, repeat: bool) {
        let event = keyboard::Event::KeyPressed {
            key: Key::Named(named),
            modified_key: Key::Named(named),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat,
        };
        let _ = crate::app::update(app, Msg::Key(event));
    }

    fn typed(app: &mut App) -> Vec<(u64, Vec<u8>)> {
        let sent = std::mem::take(&mut app.unsent);
        let input = |message| match message {
            Message::Input { session, bytes } => Some((session.0, bytes)),
            _ => None,
        };
        sent.into_iter().filter_map(input).collect()
    }

    #[test]
    fn keys_reach_nobody_in_a_review_until_the_person_types_to_them() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        app.panes = vec![pane(1), pane(2)];
        app.layout = Layout::Workshop;
        let none = Modifiers::default();
        let say = |app: &mut App, said| {
            let _ = update(app, WorkshopMsg::Stage(said));
        };
        let now = |app: &App| app.workshop.review.as_ref().and_then(Review::now);

        say(&mut app, StageMsg::Call);
        press(&mut app, Named::Enter, none, false);
        assert_eq!((now(&app), app.workshop_pane()), (None, None));
        say(&mut app, StageMsg::Gathered);
        assert_eq!((now(&app), app.workshop_pane()), (Some(1), Some(0)));
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), []);

        say(&mut app, StageMsg::Type);
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), [(1, vec![13])]);
        // The next one steps up, and the keys are the person's again.
        say(&mut app, StageMsg::Turn(true));
        press(&mut app, Named::Enter, none, false);
        assert_eq!((now(&app), typed(&mut app)), (Some(2), vec![]));
        say(&mut app, StageMsg::Type);
        press(&mut app, Named::Escape, Modifiers::SHIFT, false);
        press(&mut app, Named::Enter, none, false);
        assert_eq!((now(&app), typed(&mut app)), (Some(2), vec![]));

        // It ends: the other one is shown, and with the last everybody is gone.
        app.panes.pop();
        settle(&mut app);
        assert_eq!(now(&app), Some(1));
        app.panes.clear();
        settle(&mut app);
        assert!(app.workshop.review.is_none() && app.workshop.picked.is_none());
    }

    #[test]
    fn the_flat_page_keeps_no_walk_and_no_terminal_of_the_3d_one() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        app.panes = vec![pane(1)];
        app.layout = Layout::Workshop;
        let picked = WorkshopMsg::Stage(StageMsg::Pick(Some(Who::lead(1))));
        let _ = update(&mut app, WorkshopMsg::Walk(true));
        let _ = update(&mut app, picked);

        let _ = crate::app::update(&mut app, Msg::Workshop(WorkshopMsg::View(Mode::Flat)));
        assert!(!app.workshop.walking && app.workshop.picked.is_none() && !types(&app));
        let _ = crate::app::update(&mut app, Msg::Workshop(WorkshopMsg::Seat(Who::lead(1))));
        press(&mut app, Named::Enter, Modifiers::default(), false);
        assert_eq!(typed(&mut app), []);
    }

    #[test]
    fn the_flat_page_holds_everybody_while_the_building_has_its_desks() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        app.panes = (1..=20).map(pane).collect();
        let ids = |rooms: &[Room]| -> Vec<u64> {
            let desks = rooms.iter().flat_map(|room| &room.desks);
            desks.map(|worker| worker.id).collect()
        };

        let (all, projects) = everyone(&app);
        assert_eq!((all.len(), projects.len()), (1, 1));
        assert_eq!(ids(&all), (1..=20).collect::<Vec<_>>());
        let (seated, left) = building(&app);
        assert_eq!((ids(&seated).len(), left), (16, 4));
    }

    #[test]
    fn keys_reach_only_the_agent_whose_terminal_is_open() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        app.panes = vec![pane(1), pane(2)];
        app.layout = Layout::Workshop;
        let pick = |app: &mut App, who| {
            let picked = WorkshopMsg::Stage(StageMsg::Pick(who));
            let _ = update(app, picked);
        };
        let none = Modifiers::default();

        // Nobody chosen, or only a helper: Enter would answer a question that is not in view.
        press(&mut app, Named::Enter, none, false);
        let helper = Who {
            session: 2,
            helper: Some(7),
        };
        pick(&mut app, Some(helper));
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), []);

        pick(&mut app, Some(Who::lead(2)));
        assert_eq!(app.watched(), Some(1));
        // Still held from the walk.
        press(&mut app, Named::Space, none, true);
        assert_eq!(typed(&mut app), []);
        press(&mut app, Named::Escape, none, false);
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), [(2, vec![27]), (2, vec![13])]);

        // Another session takes the keys: the terminal closes, and Enter reaches neither.
        let _ = crate::app::update(&mut app, Msg::Focus(0));
        assert_eq!(app.workshop.picked, None);
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), []);

        pick(&mut app, Some(Who::lead(2)));
        press(&mut app, Named::Escape, Modifiers::SHIFT, false);
        press(&mut app, Named::Enter, none, false);
        assert_eq!(typed(&mut app), []);
    }
}
