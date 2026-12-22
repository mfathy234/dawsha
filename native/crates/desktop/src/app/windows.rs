//! The two windows: the main window's focus and size, and the Mini window opened, placed, remembered
//! and closed. The Mini window's place is saved in the settings as the user moves or resizes it.

use super::missions::close_engine;
use super::panes::resize_all;
use super::{prefs::change_settings, App, Msg};
use crate::mini;
use crate::settings::MiniBounds;
use crate::ui::motion::{set_reduced, system_reduced_motion};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::window;
use iced::{Point, Task};

/// Opens the Mini window if it is closed, and closes it if it is open.
pub(super) fn toggle_mini(app: &mut App) -> Task<Msg> {
    match app.mini_window.take() {
        Some(id) => {
            set_mini_checked(false);
            window::close(id)
        }
        None => open_mini(app),
    }
}

/// Sends the Mini composer text to its selected live agent, then presses Enter after the agent's paste delay.
pub(super) fn mini_send(app: &mut App) -> Task<Msg> {
    let Some(session) = app.mini_composer else {
        return Task::none();
    };
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        app.mini_composer = None;
        app.mini_draft.clear();
        app.status = "That session is no longer open.".into();
        return Task::none();
    };
    if pane.kind.agent().is_none()
        || pane.ended()
        || pane.activity == Some(dawsha_status::rules::RuleState::Blocked)
        || crate::mini::permission_prompt(pane).is_some()
    {
        app.status = "This session can't receive a message right now.".into();
        return Task::none();
    }
    let Some(bytes) = crate::chat::composer_bytes(&app.mini_draft) else {
        return Task::none();
    };
    let kind = pane.kind;
    app.mini_draft.clear();
    app.mini_composer = None;
    app.status.clear();
    app.send(Message::Input { session, bytes });
    super::chat::submit_later(session, kind)
}

/// Opens the selected session's project in Source Control so the user can review its changed files.
pub(super) fn mini_review(app: &mut App, session: SessionId) -> Task<Msg> {
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    else {
        app.status = "That session is no longer open.".into();
        return Task::none();
    };
    let folder = app.panes[index]
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .filter(|folder| !folder.is_empty())
        .or_else(|| app.settings.folder.clone());
    app.focused = index;
    app.layout = super::Layout::Files;
    app.files.set_folder(folder);
    let refresh = super::files::files_update(
        app,
        crate::files_ui::FilesMsg::SetMode(crate::files_ui::FilesMode::SourceControl),
    );
    Task::batch([refresh, show_main(app.main_window)])
}

/// Opens Chat on the selected agent or hands an existing chat over to it.
pub(super) fn mini_switch_agent(app: &mut App, session: SessionId) -> Task<Msg> {
    let Some(index) = app.panes.iter().position(|pane| {
        pane.snapshot.session == session && pane.kind.agent().is_some() && !pane.ended()
    }) else {
        app.status = "That agent is no longer available.".into();
        return Task::none();
    };
    app.focused = index;
    app.layout = super::Layout::Chat;
    let chat = if app.chat.active_session().is_some() {
        super::chat::begin_switch(app, session)
    } else {
        super::chat::open(app)
    };
    Task::batch([chat, show_main(app.main_window)])
}

fn open_mini(app: &mut App) -> Task<Msg> {
    let (id, open) = window::open(mini::window_settings(app.settings.mini_bounds));
    app.mini_window = Some(id);
    set_mini_checked(true);
    open.discard()
}

/// Brings the main window back from hidden or minimized and focuses it.
pub fn show_main(main: Option<window::Id>) -> Task<Msg> {
    match main {
        Some(id) => Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ]),
        None => Task::none(),
    }
}

/// A window event. Closing the main window quits, as Electron does, even while the Mini window is
/// open; the main window's size is kept; the Mini window's place is saved or it is forgotten when
/// closed.
pub(super) fn window_event(app: &mut App, id: window::Id, event: window::Event) -> Task<Msg> {
    if Some(id) == app.mini_window {
        return mini_event(app, id, event);
    }
    if Some(id) != app.main_window {
        return Task::none();
    }
    match event {
        window::Event::CloseRequested => super::request_quit(app),
        // Notifications are shown only while the main window is not focused.
        window::Event::Focused => {
            let task = focus_changed(app, true);
            set_reduced(system_reduced_motion());
            task
        }
        window::Event::Unfocused => focus_changed(app, false),
        window::Event::Resized(size) => {
            app.window = size;
            resize_all(app);
            Task::none()
        }
        _ => Task::none(),
    }
}

pub(super) fn focus_changed(app: &mut App, focused: bool) -> Task<Msg> {
    app.window_focused = focused;
    if !focused {
        app.away_since = app.settings.catch_up.then(std::time::Instant::now);
        return Task::none();
    }
    let Some(since) = app.away_since.take() else {
        return Task::none();
    };
    let away = std::time::Instant::now().saturating_duration_since(since);
    if !app.settings.catch_up || away < std::time::Duration::from_secs(20 * 60) {
        return Task::none();
    }
    let mut rows = app
        .panes
        .iter()
        .filter_map(|pane| {
            let label = if pane.activity == Some(dawsha_status::rules::RuleState::Blocked) {
                Some("Needs you")
            } else if pane.ended() && pane.kind.agent().is_some() {
                Some("Done")
            } else {
                None
            }?;
            Some(super::CatchUpRow {
                session: pane.snapshot.session,
                name: pane.name.clone(),
                label: label.into(),
            })
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| (row.label != "Needs you", row.name.clone()));
    if !rows.is_empty() {
        let minutes = away.as_secs() / 60;
        let hours = minutes / 60;
        let remainder = minutes % 60;
        let elapsed = if hours == 0 {
            format!("{minutes}m")
        } else if remainder == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h {remainder}m")
        };
        app.catch_up = Some(super::CatchUp {
            away: elapsed,
            rows,
        });
    }
    Task::none()
}

/// Stops the Missions engine before the app exits.
pub(super) fn quit(app: &App) -> Task<Msg> {
    app.services.runtime.stop_container_log();
    close_engine(app);
    iced::exit()
}

fn mini_event(app: &mut App, id: window::Id, event: window::Event) -> Task<Msg> {
    match event {
        window::Event::Moved(Point { x, y }) => remember(app, |b| MiniBounds { x, y, ..b }),
        window::Event::Resized(size) => remember(app, |b| MiniBounds {
            width: size.width,
            height: size.height,
            ..b
        }),
        window::Event::CloseRequested => {
            app.mini_window = None;
            set_mini_checked(false);
            window::close(id)
        }
        window::Event::Closed => {
            app.mini_window = None;
            set_mini_checked(false);
            Task::none()
        }
        _ => Task::none(),
    }
}

fn remember(app: &mut App, change: impl FnOnce(MiniBounds) -> MiniBounds) -> Task<Msg> {
    let current = app
        .settings
        .mini_bounds
        .unwrap_or_else(|| mini::bounds_of(Point::ORIGIN, mini::DEFAULT_SIZE));
    change_settings(app, |s| s.mini_bounds = Some(change(current)));
    Task::none()
}

#[cfg(windows)]
fn set_mini_checked(open: bool) {
    crate::tray::set_mini_checked(open);
}

#[cfg(not(windows))]
fn set_mini_checked(_open: bool) {}
