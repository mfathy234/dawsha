//! The Workshop page: who works in which room now, whom the person chose and whether they walk inside. It only shows
//! sessions and opens them; a question an agent asks is answered in its session.

use super::sessions::SessionsMsg;
use super::{change_settings, sidebar, App, Layout, Msg};
use crate::frame::model::{project_color, sort_projects, State};
use crate::pane::{Kind, Pane};
use crate::workshop::facts::{rooms, Room, Who, Worker};
use crate::workshop::{Decor, Light, Scenery, StageMsg};
use dawsha_core::message::HistoryRow;
use iced::keyboard::{self, Key};
use iced::Task;

/// What the page remembers while it is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkshopState {
    pub walking: bool,
    pub picked: Option<Who>,
    /// Who stands before the person, inside.
    pub near: Option<Who>,
    pub resets: u32,
    /// A key of the walk may still be held from before the terminal opened; its repeats are not for the agent.
    held: bool,
}

/// The bar over the terminal of a card.
pub const BAR: f32 = 44.0;
/// The margins of the card and the heading of the page.
const AROUND: (f32, f32) = (48.0, 100.0);
const WIDEST: f32 = 900.0;
const HIGHEST: f32 = 620.0;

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
    /// How the building looks, what stands round it and the hour: kept in the settings.
    Decor(Decor),
    Scenery(Scenery),
    Light(Light),
}

fn worker(app: &App, session: &crate::frame::model::Session, pane: &Pane) -> Worker {
    let id = pane.snapshot.session;
    let steps = app.todo_feed.get(&id);
    Worker {
        id: session.id,
        name: session.title.clone(),
        kind: pane.kind,
        state: session.state,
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

/// The rooms with their workers, and how many sessions found no desk. Terminals without an agent have none.
pub fn building(app: &App) -> (Vec<Room>, usize) {
    let sessions = sidebar::sessions(app);
    let projects = sort_projects(
        &sidebar::projects(app),
        app.settings.sidebar.sort,
        &sessions,
    );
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
            desks: desks.collect(),
        }
    });
    rooms(held.collect())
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
    let lead = app.workshop.picked.is_some_and(|who| who.helper.is_none());
    if lead && app.workshop_pane().is_none() {
        app.workshop.picked = None;
    }
}

pub(super) fn update(app: &mut App, message: WorkshopMsg) -> Task<Msg> {
    match message {
        WorkshopMsg::Decor(decor) => change_settings(app, |s| s.workshop.decor = decor),
        WorkshopMsg::Scenery(scenery) => change_settings(app, |s| s.workshop.scenery = scenery),
        WorkshopMsg::Light(light) => change_settings(app, |s| s.workshop.light = light),
        other => return walk(app, other),
    }
    Task::none()
}

fn walk(app: &mut App, message: WorkshopMsg) -> Task<Msg> {
    let state = &mut app.workshop;
    match message {
        WorkshopMsg::Stage(StageMsg::Pick(picked)) => {
            (state.picked, state.held) = (picked, picked.is_some());
            opened(app);
        }
        WorkshopMsg::Stage(StageMsg::Near(near)) => state.near = near,
        WorkshopMsg::Stage(StageMsg::Leave) | WorkshopMsg::Walk(false) => {
            (state.walking, state.picked) = (false, None);
        }
        WorkshopMsg::Walk(true) => (state.walking, state.picked) = (true, None),
        WorkshopMsg::Reset => {
            state.resets += 1;
            (state.walking, state.picked) = (false, None);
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
        WorkshopMsg::Decor(_) | WorkshopMsg::Scenery(_) | WorkshopMsg::Light(_) => {}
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
    if app.workshop_pane().is_none() || app.show_settings || app.dialog_open() {
        return false;
    }
    app.workshop.held &= repeat;
    let escape = matches!(key, Key::Named(keyboard::key::Named::Escape));
    if escape && modifiers.shift() {
        app.workshop.picked = None;
        return true;
    }
    app.workshop.held
}

/// Whether the page is the one on screen with nothing over it, so the keys are the walk's.
pub fn has_keys(app: &App) -> bool {
    let here = app.layout == Layout::Workshop && app.workshop_pane().is_none();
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
