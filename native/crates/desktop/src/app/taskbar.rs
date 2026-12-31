//! Keeps the main window's taskbar button (badge, progress and flash), or the badge of the Dock icon, in step with the
//! sessions.

use super::{App, Msg};
use dawsha_core::ids::SessionId;
use dawsha_winsafe::{TaskbarProgress, TaskbarState};
use iced::window::{self, UserAttention};
use iced::Task;
#[cfg(not(target_os = "macos"))]
use iced_runtime::window::raw_window_handle::RawWindowHandle;
use std::collections::HashSet;

/// The highest count the badge and the window title say, as released.
const MOST_WAITING: usize = 99;

/// What the taskbar button shows and what is still to be sent to it.
#[derive(Debug)]
pub struct TaskbarButton {
    progress: Option<TaskbarProgress>,
    /// What the button was last given; None after a failure, so that it is given again.
    shown: Option<TaskbarState>,
    busy: bool,
    failed: bool,
    waiting: HashSet<SessionId>,
    flash: bool,
}

impl Default for TaskbarButton {
    fn default() -> Self {
        Self {
            progress: None,
            // A new button shows nothing.
            shown: Some(TaskbarState::default()),
            busy: false,
            failed: false,
            waiting: HashSet::new(),
            flash: false,
        }
    }
}

impl TaskbarButton {
    /// Windows made a new, empty button: the window became visible again. The Dock icon stays, so it is only given its
    /// badge again.
    pub(super) fn made_anew(&mut self) {
        self.shown = (!cfg!(target_os = "macos")).then(TaskbarState::default);
    }

    /// Tries a failed update again.
    pub(super) fn retry(&mut self) {
        if self.failed {
            self.shown = None;
        }
    }
}

/// The count shown to the person.
pub fn badge_count(waiting: usize) -> usize {
    waiting.min(MOST_WAITING)
}

/// Picks the progress to show after a terminal reported or ended: errors first, then paused,
/// then the furthest along.
pub(super) fn progress_changed(app: &mut App) {
    app.taskbar.progress = app
        .terminal_progress
        .values()
        .filter(|(state, percent)| *state != 0 && *percent <= 100)
        .max_by_key(|(state, percent)| {
            let priority = match state {
                2 => 4,
                4 => 3,
                1 => 2,
                3 => 1,
                _ => 0,
            };
            (priority, *percent)
        })
        .map(|&(state, percent)| TaskbarProgress { state, percent });
}

/// Asks for a flash when a session starts waiting while the window is not focused.
pub(super) fn note_waiting(app: &mut App) {
    let now: HashSet<SessionId> = app
        .panes
        .iter()
        .filter(|pane| pane.activity == Some(dawsha_status::rules::RuleState::Blocked))
        .map(|pane| pane.snapshot.session)
        .collect();
    if !app.window_is_focused && !now.is_subset(&app.taskbar.waiting) {
        app.taskbar.flash = true;
    }
    app.taskbar.waiting = now;
}

/// Sends what changed to the button. It costs two comparisons when nothing did.
pub(super) fn sync(app: &mut App) -> Task<Msg> {
    let Some(main) = app.main_window else {
        return Task::none();
    };
    let flash = if std::mem::take(&mut app.taskbar.flash) {
        window::request_user_attention(main, Some(UserAttention::Critical))
    } else {
        Task::none()
    };
    let state = TaskbarState {
        waiting: badge_count(app.waiting),
        // The Dock shows no progress.
        progress: app.taskbar.progress.filter(|_| !cfg!(target_os = "macos")),
    };
    // One update at a time, so an older one can never land after a newer one.
    if !cfg!(any(windows, target_os = "macos"))
        || app.taskbar.busy
        || app.taskbar.shown == Some(state)
    {
        return flash;
    }
    app.taskbar.busy = true;
    app.taskbar.shown = Some(state);
    // The Dock may only be touched on the window's own thread, where this runs.
    #[cfg(target_os = "macos")]
    let update = window::run(main, move |_| {
        let mut dock = dawsha_winsafe::SystemTaskbar { hwnd: 0 };
        dawsha_winsafe::taskbar::TaskbarSink::apply(&mut dock, state)
    })
    .map(Msg::TaskbarUpdated);
    #[cfg(not(target_os = "macos"))]
    let update = window::run(main, handle).then(move |hwnd| {
        crate::work::perform(
            async move {
                let hwnd = hwnd?;
                tokio::task::spawn_blocking(move || {
                    let mut taskbar = dawsha_winsafe::SystemTaskbar { hwnd };
                    dawsha_winsafe::taskbar::TaskbarSink::apply(&mut taskbar, state)
                })
                .await
                .map_err(|_| "The taskbar update could not finish.".to_string())?
            },
            Msg::TaskbarUpdated,
        )
    });
    Task::batch([flash, update])
}

/// Records how an update ended. A failure is logged once until an update works again.
pub(super) fn updated(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    app.taskbar.busy = false;
    let failed_before = std::mem::replace(&mut app.taskbar.failed, result.is_err());
    match result {
        Err(error) if !failed_before => log(error),
        _ => Task::none(),
    }
}

/// Writes one line to the log, off the window's thread.
pub(super) fn log(line: String) -> Task<Msg> {
    Task::future(async move { dawsha_supervisor::paths::log(&line) }).discard()
}

#[cfg(not(target_os = "macos"))]
fn handle(window: &dyn window::Window) -> Result<isize, String> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Ok(handle.hwnd.get()),
        _ => Err("The window has no taskbar handle.".to_string()),
    }
}
