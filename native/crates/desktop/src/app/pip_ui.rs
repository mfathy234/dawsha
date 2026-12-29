//! Pip under the person's hand: drag and throw, the right-click menu, the focus countdown, naps and the
//! introduction Pip gives the first time.

use super::companion::{count, pet_counted};
use super::pip_life::{burst, corner};
use super::prefs::change_settings;
use super::{update, App, Msg};
use crate::mini::Pill;
use crate::pip_life::{Note, NoteKind, Walk, CHEER_FOR, RECAP_FOR};
use crate::pip_stats::Stat;
use crate::services::now_millis;
use iced::{Point, Task};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const DRAG_FROM: f32 = 5.0;
const THROW_MAX: f32 = 900.0;
const THROW_FOR: f32 = 0.2;
const TWICE: Duration = Duration::from_millis(400);
const EDGE: f32 = 8.0;
pub const FOCUS_MS: i64 = 25 * 60 * 1000;

#[derive(Debug, Clone, Copy)]
pub struct Drag {
    origin: Point,
    /// Where on Pip it was taken hold of.
    grip: (f32, f32),
    pub at: (f32, f32),
    last: (Point, Instant),
    speed: (f32, f32),
    moved: bool,
    /// How far its top left corner may go.
    room: Room,
}

impl Drag {
    /// Where it is held, once it was really moved.
    pub fn held_at(&self) -> Option<(f32, f32)> {
        self.moved.then_some(self.at)
    }

    /// The drag once the pointer is at `point`.
    #[must_use]
    pub fn to(mut self, point: Point, now: Instant) -> Self {
        self.moved |= (point.x - self.origin.x).hypot(point.y - self.origin.y) >= DRAG_FROM;
        // Each layer that moves with it reports the same move.
        if self.moved && point != self.last.0 {
            self.at = within(self.room, (point.x - self.grip.0, point.y - self.grip.1));
            let seconds = now.saturating_duration_since(self.last.1).as_secs_f32();
            if seconds > 0.0 {
                let speed =
                    |to: f32, from: f32| ((to - from) / seconds).clamp(-THROW_MAX, THROW_MAX);
                self.speed = (speed(point.x, self.last.0.x), speed(point.y, self.last.0.y));
            }
            self.last = (point, now);
        }
        self
    }
}

#[derive(Debug, Default)]
pub struct PipUi {
    /// The pointer in the main window.
    pub cursor: Option<Point>,
    /// Moved by the companion's own layer as the pointer moves, so a drag rebuilds no screen.
    pub drag: Rc<Cell<Option<Drag>>>,
    /// Where the right-click menu is, and when it opened.
    pub menu: Option<(Point, Instant)>,
    pub napping: bool,
    /// The step of the introduction on screen.
    pub intro: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum PipMsg {
    /// Where the pointer is as a companion is pressed.
    At(Point),
    Press,
    Release,
    Menu,
    CloseMenu,
    ShowNeeds,
    Start,
    Recap,
    Focus,
    Pet,
    Play,
    /// One of the treats of [`Who::treats`](crate::companion_prefs::Who::treats).
    Give(crate::gesture::Gesture),
    Switch,
    /// The scene with the second companion.
    Together,
    Nap,
    Customize,
    Hide,
    IntroNext,
    IntroSkip,
    ReplayIntro,
}

/// How far Pip's top left corner may go. The second companion at its left stays in the window too.
#[derive(Debug, Clone, Copy)]
struct Room {
    left: f32,
    right: f32,
    bottom: f32,
}

fn room(app: &App) -> Room {
    let size = app.settings.pip.size.pixels();
    let left = EDGE + super::pip_seat::beside(app, size);
    Room {
        left,
        right: (app.window.width - size - EDGE).max(left),
        bottom: (app.window.height - size - EDGE).max(EDGE),
    }
}

fn within(room: Room, (left, top): (f32, f32)) -> (f32, f32) {
    (
        left.clamp(room.left, room.right),
        top.clamp(EDGE, room.bottom),
    )
}

pub(crate) fn inside(app: &App, (left, top): (f32, f32)) -> (f32, f32) {
    within(room(app), (left, top))
}

/// The point a saved spot stands for in this window.
pub(crate) fn from_spot(app: &App, (x, y): (f32, f32)) -> (f32, f32) {
    let room = room(app);
    (
        room.left + x * (room.right - room.left),
        EDGE + y * (room.bottom - EDGE),
    )
}

fn to_spot(app: &App, (left, top): (f32, f32)) -> (f32, f32) {
    let room = room(app);
    let share =
        |at: f32, from: f32, far: f32| ((at - from) / (far - from).max(1.0)).clamp(0.0, 1.0);
    (
        share(left, room.left, room.right),
        share(top, EDGE, room.bottom),
    )
}

/// Where Pip is now: in the hand, on its way, or in its place.
pub(crate) fn place(app: &App, now: Instant) -> (f32, f32) {
    if let Some(drag) = app.pip_ui.drag.get().filter(|drag| drag.moved) {
        return drag.at;
    }
    app.pip_life
        .walk
        .map_or_else(|| corner(app), |walk| walk.at(now, app.reduced_motion))
}

fn waiting(app: &App) -> Vec<(usize, u64, String)> {
    crate::mini::rows(&app.panes)
        .into_iter()
        .filter(|row| row.pill == Pill::NeedsYou)
        .filter_map(|row| {
            let session = app.panes.get(row.pane)?.snapshot.session.0;
            Some((row.pane, session, row.title))
        })
        .collect()
}

pub(super) fn update_pip(app: &mut App, message: PipMsg) -> Task<Msg> {
    let now = Instant::now();
    match message {
        PipMsg::At(point) => app.pip_ui.cursor = Some(point),
        PipMsg::Press => {
            if let Some(cursor) = app.pip_ui.cursor {
                let at = place(app, now);
                app.pip_life.walk = None;
                app.pip_ui.menu = None;
                app.pip_ui.drag.set(Some(Drag {
                    origin: cursor,
                    grip: (cursor.x - at.0, cursor.y - at.1),
                    at,
                    last: (cursor, now),
                    speed: (0.0, 0.0),
                    moved: false,
                    room: room(app),
                }));
            }
        }
        PipMsg::Release => return release(app, now),
        PipMsg::Menu => {
            app.pip_ui.drag.set(None);
            app.pip_ui.menu = app.pip_ui.cursor.map(|cursor| (cursor, now));
        }
        PipMsg::CloseMenu => {
            let twice = app
                .pip_ui
                .menu
                .take()
                .is_some_and(|(_, at)| now.saturating_duration_since(at) < TWICE);
            if twice {
                pet_counted(app);
            }
        }
        PipMsg::ShowNeeds => {
            app.pip_ui.menu = None;
            if let Some((pane, _, _)) = waiting(app).first() {
                return update(app, Msg::MiniFocus(*pane));
            }
        }
        PipMsg::Start => {
            app.pip_ui.menu = None;
            return update(app, Msg::ToggleNew);
        }
        PipMsg::Recap => {
            app.pip_ui.menu = None;
            recap(app, now);
        }
        PipMsg::Focus => {
            app.pip_ui.menu = None;
            let until = if app.settings.pip.focus_until > 0 {
                0
            } else {
                now_millis() + FOCUS_MS
            };
            change_settings(app, |settings| settings.pip.focus_until = until);
        }
        PipMsg::Pet => {
            app.pip_ui.menu = None;
            app.pip_ui.napping = false;
            app.companion.hop();
            pet_counted(app);
            super::pip_play::pleased(app);
        }
        PipMsg::Play => {
            app.pip_ui.menu = None;
            super::pip_play::toy(app);
        }
        PipMsg::Give(crate::gesture::Gesture::Belly) => return update_pip(app, PipMsg::Pet),
        PipMsg::Give(treat) => {
            app.pip_ui.menu = None;
            super::pip_play::give(app, treat);
        }
        PipMsg::Together => {
            app.pip_ui.menu = None;
            super::pip_play::scene_now(app);
        }
        PipMsg::Switch => {
            app.pip_ui.menu = None;
            let who = app.settings.pip.who.next();
            let change = crate::companion_prefs::PipChange::Who(who);
            return update(app, Msg::HomeBoard(super::HomeBoardMsg::Pip(change)));
        }
        PipMsg::Nap => {
            app.pip_ui.menu = None;
            app.pip_ui.napping = !app.pip_ui.napping;
            if app.pip_ui.napping {
                count(app, Stat::Nap);
            }
        }
        PipMsg::Customize => {
            app.pip_ui.menu = None;
            return update(app, Msg::HomeBoard(super::HomeBoardMsg::CustomizePip));
        }
        PipMsg::Hide => {
            app.pip_ui.menu = None;
            return update(app, Msg::SetCompanion(false));
        }
        PipMsg::IntroNext => match app.pip_ui.intro {
            Some(step) if step + 1 < app.settings.pip.who.intro().len() => {
                app.pip_ui.intro = Some(step + 1);
            }
            Some(_) => end_intro(app, now),
            None => {}
        },
        PipMsg::IntroSkip => end_intro(app, now),
        PipMsg::ReplayIntro => {
            app.pip_ui.intro = None;
            change_settings(app, |settings| {
                settings.companion = true;
                settings.pip.intro_seen = false;
            });
        }
    }
    Task::none()
}

/// A drag ends where it was let go, or a little further when thrown; a press without one is a click.
fn release(app: &mut App, now: Instant) -> Task<Msg> {
    let Some(drag) = app.pip_ui.drag.take() else {
        return Task::none();
    };
    if !drag.moved {
        if !waiting(app).is_empty() {
            return update(app, Msg::PetPressed);
        }
        app.pip_ui.menu = app.pip_ui.cursor.map(|cursor| (cursor, now));
        return Task::none();
    }
    let still = app.reduced_motion || now.saturating_duration_since(drag.last.1) > TWICE / 4;
    let thrown = if still {
        drag.at
    } else {
        inside(
            app,
            (
                drag.at.0 + drag.speed.0 * THROW_FOR,
                drag.at.1 + drag.speed.1 * THROW_FOR,
            ),
        )
    };
    let spot = to_spot(app, thrown);
    change_settings(app, |settings| settings.pip.spot = Some(spot));
    if thrown != drag.at {
        app.pip_life.walk = Some(Walk {
            from: drag.at,
            to: corner(app),
            since: now,
            home: true,
        });
    }
    let arrives = if thrown == drag.at {
        now
    } else {
        now + crate::pip_life::WALK
    };
    super::pip_play::landed(app, arrives);
    Task::none()
}

fn recap(app: &mut App, now: Instant) {
    use chrono::Timelike;
    // Pip only knows what it saw: since midnight, or since Dawsha was opened today.
    let passed = chrono::Local::now().time().num_seconds_from_midnight();
    let midnight = now.checked_sub(Duration::from_secs(u64::from(passed)));
    let since = midnight.map_or(app.started, |midnight| midnight.max(app.started));
    let mut told = super::pip_life::recap(app, since, now);
    if told.is_empty() {
        told.lines = vec![app.settings.pip.who.quiet_day().to_string()];
    }
    let title = if since == app.started {
        "Since you opened Dawsha"
    } else {
        "Your day so far"
    };
    let note = super::pip_life::recap_note(title.to_string(), told, now + RECAP_FOR);
    app.pip_life.note = Some(note);
}

fn end_intro(app: &mut App, now: Instant) {
    app.pip_ui.intro = None;
    change_settings(app, |settings| settings.pip.intro_seen = true);
    app.companion.hop();
    burst(app, 3, false);
    app.pip_life.say(Note {
        kind: NoteKind::Cheer,
        title: None,
        sessions: Vec::new(),
        lines: vec![app.settings.pip.who.goodbye().to_string()],
        actions: Vec::new(),
        until: Some(now + CHEER_FOR),
    });
}

/// Ends the focus countdown and starts the introduction once nothing else is in front.
pub(super) fn tick(app: &mut App, now: Instant) {
    if !app.settings.companion {
        app.pip_ui.drag.set(None);
        app.pip_ui.menu = None;
        app.pip_ui.intro = None;
        return;
    }
    let until = app.settings.pip.focus_until;
    let clock = now_millis();
    if until > 0 && clock >= until {
        change_settings(app, |settings| settings.pip.focus_until = 0);
        if clock - until < 10_000 {
            app.companion.hop();
            burst(app, 4, false);
            app.pip_life.say(Note {
                kind: NoteKind::Cheer,
                title: None,
                sessions: Vec::new(),
                lines: vec![app.settings.pip.who.focus_done().to_string()],
                actions: Vec::new(),
                until: Some(now + CHEER_FOR),
            });
        }
    }
    if app.pip_ui.intro.is_none()
        && !app.settings.pip.intro_seen
        && app.window_visible
        && !app.show_settings
        && !app.show_new
        && !app.dialog_open()
    {
        app.pip_ui.intro = Some(0);
    }
}
