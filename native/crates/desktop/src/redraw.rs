//! Which windows a message changed. The toolkit rebuilds every window after every message; it repaints only the ones
//! named here (`vendor/iced_winit`). A person's message repaints both at once. What the clock, a background read or
//! terminal output brings repaints a window only when what that window shows can differ.

use crate::app::{App, Layout};
use crate::mini;
use dawsha_core::ids::SessionId;
use iced::window;
use std::fmt::{Debug, Write as _};
use std::hash::{DefaultHasher, Hasher};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long after a person's message the clock still repaints, for work that waits a moment before it shows.
const TOUCHED: Duration = Duration::from_millis(500);
/// How long a minimised main window is still built after a person's message.
const SLEEP_AFTER: Duration = Duration::from_secs(2);
/// The longest the main window keeps a picture the fingerprint does not see into, such as an elapsed time.
const STALE_BUSY: Duration = Duration::from_secs(1);
const STALE_IDLE: Duration = Duration::from_secs(2);
/// Mini repaints at most this often by itself, and at least every [`MINI_STALE`].
const MINI_APART: Duration = Duration::from_millis(100);
const MINI_STALE: Duration = Duration::from_secs(5);

/// What brought a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Something the person did, or anything that answers it.
    Person,
    /// Terminal output; [`Redraw::main`] is marked as each line is applied.
    Output,
    /// A timer.
    Clock,
    /// A background read that runs by itself.
    Report,
    /// Something that says itself, by marking [`Redraw`], whether it changed what a window shows.
    Quiet,
}

#[derive(Debug, Default)]
struct Shown {
    print: u64,
    at: Option<Instant>,
}

impl Shown {
    fn older(&self, now: Instant, age: Duration) -> bool {
        self.at.is_none_or(|at| now.duration_since(at) >= age)
    }
}

/// The windows the last message changed, and what each showed when it was last repainted.
#[derive(Debug, Default)]
pub struct Redraw {
    pub main: bool,
    pub mini: bool,
    /// Repaint both, whatever the fingerprints say.
    pub all: bool,
    stale: bool,
    touched: Option<Instant>,
    main_shown: Shown,
    mini_shown: Shown,
}

/// Feeds what `Debug` writes straight into a hasher, so nothing is built to be compared.
struct Print(DefaultHasher);

impl std::fmt::Write for Print {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

impl Print {
    fn new() -> Self {
        Self(DefaultHasher::new())
    }

    fn add(&mut self, value: impl Debug) {
        // Writing into a hasher cannot fail.
        let _ = write!(self, "{value:?};");
    }
}

fn add_orchestrator(print: &mut Print, app: &App) {
    for run in &app.orchestrator.runs {
        print.add((&run.id, run.state, &run.session, run.decisions.len()));
        for task in &run.tasks {
            let done = task.steps.iter().filter(|step| step.done).count();
            let step = task.steps.iter().find(|step| !step.done);
            print.add((&task.id, &task.state, &task.session, task.attempts));
            print.add((done, step.map(|step| &step.text), task.steps.len()));
            print.add((task.checks.len(), task.changed.len(), &task.summary));
        }
        for question in &run.questions {
            print.add((&question.id, question.for_person, &question.answer));
        }
    }
}

fn main_print(app: &App) -> u64 {
    let mut print = Print::new();
    print.add((app.layout, app.focused, app.waiting, &app.status));
    print.add((
        app.companion.working,
        app.companion.needs,
        app.companion.asleep,
    ));
    if app.layout == Layout::Slow {
        print.add(&app.slow.uses);
    }
    print.add(crate::app::db::beside::print(app));
    for pane in &app.panes {
        let session = pane.snapshot.session;
        print.add((
            session,
            &pane.name,
            pane.activity,
            pane.ended(),
            pane.behind,
        ));
        print.add((
            pane.offset,
            &pane.agent_session,
            app.todo_feed.get(&session),
            app.todo_plans.get(&session),
        ));
        print.add(crate::app::silence::silent_minutes(app, pane));
        print.add(app.carry_on.limits.waiting_until(session));
    }
    for item in &app.settings.home_todos {
        print.add((&item.id, item.done, item.hidden, item.changed_at));
        print.add((item.text.len(), item.body.len(), item.links.len()));
    }
    print.add((&app.turns.offer, &app.limit_warning));
    print.add(crate::view::limit_numbers(app));
    add_orchestrator(&mut print, app);
    print.add((app.db.agents.revision, &app.db.selected, app.db.active));
    print.add(app.db.docs.len());
    print.0.finish()
}

fn mini_print(app: &App, now: Instant) -> u64 {
    let mut print = Print::new();
    print.add((app.companion.mood(now), app.companion.hops()));
    print.add(app.pip_life.play.current());
    let selected = app.mini.selected;
    for row in mini::visible_rows(&app.panes, &app.mini_hidden) {
        let Some(pane) = app.panes.get(row.pane) else {
            continue;
        };
        let session = pane.snapshot.session;
        print.add((session, &row.title, row.kind, row.pill, row.pane));
        print.add((app.todo_feed.get(&session), app.todo_plans.get(&session)));
        print.add(app.pr_watch.states.get(&session.0.to_string()));
        print.add(mini::permission_prompt(pane));
        print.add(crate::app::live_info::pane_changes(app, pane));
        if selected == Some(session) || row.pill == mini::Pill::NeedsYou {
            print.add(crate::view::mini_screen(pane));
        }
    }
    print.add((app.mini_hidden.len(), &app.mini.exchange));
    print.add(
        app.mini
            .sent
            .map(|(of, at)| (of, at.elapsed() < crate::app::SENT_FOR)),
    );
    add_orchestrator(&mut print, app);
    print.0.finish()
}

impl App {
    /// Whether the main window's picture can be seen at all.
    pub fn main_on_screen(&self) -> bool {
        self.window_visible && !self.main_minimized
    }

    /// Whether the main window need not be built: it is minimised and the person has not asked for anything lately.
    /// What they asked for may still move focus or a scroll in it.
    pub fn main_sleeps(&self) -> bool {
        self.main_minimized
            && self
                .redraw
                .touched
                .is_none_or(|at| at.elapsed() >= SLEEP_AFTER)
    }

    /// Notes that `session` printed: the main window repaints when it draws that session's text.
    pub(crate) fn printed_by(&mut self, session: SessionId) {
        if self.redraw.main || !self.main_on_screen() {
            return;
        }
        let pane = self
            .panes
            .iter()
            .position(|pane| pane.snapshot.session == session);
        // Home draws the last lines of sessions on its cards; a session with no pane is the drawer's.
        self.redraw.main = self.layout == Layout::Home
            || pane.is_none_or(|index| {
                self.chat_on_screen(session)
                    || self
                        .work_out_visible()
                        .iter()
                        .any(|(shown, _)| *shown == index)
            });
    }
}

/// Decides, after one message, which windows are repainted. The answer is in [`Redraw::main`] and [`Redraw::mini`].
pub fn settle(app: &mut App, cause: Cause, now: Instant) {
    let busy = app.companion.working + app.waiting > 0;
    let all = std::mem::take(&mut app.redraw.all) || cause == Cause::Person;
    if cause == Cause::Person {
        app.redraw.touched = Some(now);
    }
    if cause == Cause::Report {
        app.redraw.stale = true;
    }
    let mut main = app.redraw.main || all;
    if !main && matches!(cause, Cause::Clock | Cause::Report) && app.main_on_screen() {
        let redraw = &app.redraw;
        let age = if busy || redraw.stale {
            STALE_BUSY
        } else {
            STALE_IDLE
        };
        main = cause == Cause::Clock
            && (redraw.main_shown.older(now, age)
                || redraw
                    .touched
                    .is_some_and(|at| now.duration_since(at) < TOUCHED)
                || app.recording_replay.is_some())
            || redraw.main_shown.print != main_print(app);
    }
    let mut mini = app.mini_window.is_some() && all;
    if app.mini_window.is_some() && !mini && app.redraw.mini_shown.older(now, MINI_APART) {
        mini = app.redraw.mini_shown.print != mini_print(app, now)
            || cause == Cause::Clock && app.redraw.mini_shown.older(now, MINI_STALE);
    }
    if main {
        app.redraw.main_shown = Shown {
            print: main_print(app),
            at: Some(now),
        };
        app.redraw.stale = false;
    }
    if mini {
        app.redraw.mini_shown = Shown {
            print: mini_print(app, now),
            at: Some(now),
        };
    }
    app.redraw.main = main;
    app.redraw.mini = mini;
}

/// What the toolkit has not asked for yet.
#[derive(Default)]
struct Pending {
    all: bool,
    windows: Vec<window::Id>,
}

static PENDING: Mutex<Pending> = Mutex::new(Pending {
    all: false,
    windows: Vec::new(),
});

/// Hands the marks of the message just applied to the toolkit.
pub fn publish(app: &mut App) {
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    let main = std::mem::take(&mut app.redraw.main);
    let mini = std::mem::take(&mut app.redraw.mini);
    // A window that is not known yet, or a second one, cannot be named: repaint every window.
    if main && app.main_window.is_none() {
        pending.all = true;
    }
    pending.windows.extend(app.main_window.filter(|_| main));
    pending.windows.extend(app.mini_window.filter(|_| mini));
}

/// The windows to repaint, taken by the toolkit after a batch of messages.
pub fn take() -> Option<Vec<window::Id>> {
    let taken = std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner));
    if taken.all {
        return None;
    }
    if taken.windows.is_empty() {
        // Nothing will be drawn, so the reader of what arrives must not wait for a frame.
        crate::wake::drawn();
    }
    Some(taken.windows)
}
