//! The two windows: the main window's focus and size, and the Mini window opened, placed, remembered
//! and closed. The Mini window's place is saved in the settings as the user moves or resizes it.

use super::missions::close_engine;
use super::panes::resize_all;
use super::{prefs::change_settings, App, MiniMsg, Msg};
use crate::mini;
use crate::settings::{MiniBounds, Settings};
use dawsha_core::ids::SessionId;
use dawsha_system::{close_action, CloseAction, CloseBehavior};
use iced::window;
use iced::{Point, Task};
use std::time::Duration;

/// How long the Mini window rests before its place is written.
const SETTLE: Duration = Duration::from_millis(400);
/// Coordinates below this are where Windows parks a minimised window.
const PARKED: f32 = -30000.0;

/// Opens the Mini window if it is closed, and closes it if it is open.
pub(super) fn toggle_mini(app: &mut App) -> Task<Msg> {
    match app.mini_window.take() {
        Some(id) => {
            save_mini_bounds(app);
            set_mini_checked(false);
            window::close(id)
        }
        None => open_mini(app),
    }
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
    super::sidebar::mark_seen(app, session.0);
    app.focused = index;
    app.layout = super::Layout::Files;
    app.files.set_folder(folder);
    let refresh = super::files::files_update(
        app,
        crate::files_ui::FilesMsg::SetMode(crate::files_ui::FilesMode::SourceControl),
    );
    Task::batch([refresh, show_main(app.main_window)])
}

fn open_mini(app: &mut App) -> Task<Msg> {
    let (id, open) = window::open(mini::window_settings(
        app.settings.mini_bounds,
        app.settings.mini_folded,
    ));
    app.mini_window = Some(id);
    set_mini_checked(true);
    // A place saved on a screen that is gone is brought back once the window exists.
    open.then(window::raw_id::<Msg>)
        .map(|window| Msg::Mini(MiniMsg::Placed(window)))
}

/// Moves the Mini window with the pointer while its button is held.
pub(super) fn drag_mini(app: &App) -> Task<Msg> {
    app.mini_window.map_or_else(Task::none, window::drag)
}

/// Resizes the Mini window from the edge or corner that was taken.
pub(super) fn resize_mini(app: &App, edge: window::Direction) -> Task<Msg> {
    app.mini_window
        .map_or_else(Task::none, |id| window::drag_resize(id, edge))
}

/// Makes the Mini window as high as its header, or as high as it was before.
pub(super) fn fold_mini(app: &App) -> Task<Msg> {
    let Some(id) = app.mini_window else {
        return Task::none();
    };
    let folded = app.settings.mini_folded;
    let saved = app
        .settings
        .mini_bounds
        .map_or(mini::DEFAULT_SIZE, |b| iced::Size::new(b.width, b.height));
    let (least, most) = mini::size_limits(folded);
    let resized = window::set_min_size(id, Some(least))
        .chain(window::set_max_size(id, Some(most)))
        .chain(window::resize(id, mini::shown_size(saved, folded)));
    if folded {
        return resized;
    }
    // Unfolding near the bottom of the screen would run past it.
    resized.chain(window::raw_id::<Msg>(id).map(|window| Msg::Mini(MiniMsg::Placed(window))))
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

/// What a second start, a jump list entry or this start's own arguments asked for.
pub(super) fn handover(app: &mut App, asks: Vec<crate::single::Ask>) -> Task<Msg> {
    use crate::single::Ask;
    let tasks: Vec<Task<Msg>> = asks
        .into_iter()
        .map(|ask| match ask {
            Ask::Show => {
                app.window_visible = true;
                show_main(app.main_window)
            }
            Ask::MiniWindow if app.mini_window.is_none() => open_mini(app),
            Ask::MiniWindow => Task::none(),
            Ask::NewSession(None) => Task::done(Msg::ToggleNew),
            // Only a folder the person already added as a project starts an agent unasked.
            Ask::NewSession(Some(folder)) if known_project(app, &folder) => {
                super::launch::spawn_launcher(app, 1, Vec::new(), folder);
                Task::none()
            }
            Ask::NewSession(Some(folder)) | Ask::Folder(folder) => {
                Task::done(Msg::UseFolder(folder))
            }
        })
        .collect();
    Task::batch(tasks)
}

fn known_project(app: &App, folder: &str) -> bool {
    app.settings
        .recent_folders
        .iter()
        .chain(app.settings.sidebar.projects.iter().map(|p| &p.folder))
        .any(|known| crate::recent::same(known, folder))
}

/// Opens the Mini window when the main one was minimised and the person asked for that.
pub(super) fn minimized(app: &mut App, minimized: bool) -> Task<Msg> {
    app.main_minimized = minimized;
    if minimized && app.settings.mini_on_minimize && app.mini_window.is_none() {
        return open_mini(app);
    }
    Task::none()
}

/// Says once that closing the window left Dawsha running.
fn tray_notice(app: &mut App) {
    if app.settings.tray_notice_shown {
        return;
    }
    change_settings(app, |settings| settings.tray_notice_shown = true);
    let text = dawsha_system::NotificationText {
        title: "Dawsha is still running in the tray".to_string(),
        body: "Choose Show Dawsha from the tray to return.".to_string(),
        attribution: "Dawsha".to_string(),
    };
    if let Err(error) = crate::notify_toast::show(&text, !app.settings.notification_sound, 0, None)
    {
        app.status = error;
    }
}

/// How many recent projects the jump list offers, as Dawsha 1's does.
const JUMP_PROJECTS: usize = 5;

/// Keeps the taskbar's right-click menu at "New session" and the recent projects.
pub(super) fn refresh_jump_list(app: &mut App) {
    let Some(written) = &app.jump_folders else {
        return;
    };
    let folders: Vec<String> = app
        .settings
        .recent_folders
        .iter()
        .take(JUMP_PROJECTS)
        .cloned()
        .collect();
    if *written == folders {
        return;
    }
    let entry = |title: &str, arguments: String| dawsha_winsafe::JumpEntry {
        title: title.to_string(),
        arguments,
    };
    let projects: Vec<_> = folders
        .iter()
        .map(|folder| {
            entry(
                &crate::cli::project_name(app, folder),
                format!("--new-session={}", crate::single::encode(folder)),
            )
        })
        .collect();
    let tasks = [
        entry("New session", "--new-session".to_string()),
        entry("Mini window", "--mini-window".to_string()),
    ];
    app.jump_folders = Some(folders);
    std::thread::spawn(move || {
        // Windows privacy settings may refuse custom jump lists; there is nothing to do about it.
        let _ = dawsha_winsafe::set_jump_list("New Claude session", &projects, &tasks);
    });
}

/// A window event. Closing the main window quits, as Dawsha 1 does, even while the Mini window is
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
        window::Event::FileDropped(path) if app.chat_shown() => super::chat::attach_path(app, path),
        window::Event::CloseRequested => close_main(app, id),
        // Notifications are shown only while the main window is not focused.
        window::Event::Focused => {
            if app.remote_access_enabled {
                if let Some(sender) = &app.remote_command_sender {
                    if sender
                        .send(crate::remote_service::RemoteCommand::CheckHealth)
                        .is_err()
                    {
                        app.remote_status = "The remote access service is unavailable.".to_owned();
                    }
                }
            }
            if !app.window_visible {
                app.taskbar.made_anew();
            }
            app.window_visible = true;
            app.window_is_focused = true;
            app.main_minimized = false;
            let task = focus_changed(app, true);
            super::status::apply_motion(app);
            crate::ui::focus::set_high_contrast(dawsha_winsafe::high_contrast());
            task
        }
        window::Event::Unfocused => {
            app.window_is_focused = false;
            let task = focus_changed(app, false);
            if app.settings.mini_on_minimize && app.mini_window.is_none() {
                let asked =
                    window::is_minimized(id).map(|state| Msg::MainMinimized(state == Some(true)));
                return Task::batch([task, asked]);
            }
            task
        }
        window::Event::Resized(size) => {
            app.main_minimized = size.width < 1.0 || size.height < 1.0;
            // A minimised window has no size. Its terminals keep theirs, or every agent would draw itself
            // again in the smallest one and lose the line that says it works.
            if app.main_minimized {
                return Task::none();
            }
            app.window = size;
            resize_all(app);
            super::title_bar::resized(app, id)
        }
        window::Event::Moved(_) => {
            super::title_bar::moved(app);
            Task::none()
        }
        window::Event::FileHovered(path) => {
            if app.drop_gesture_done {
                app.dropped_file_count = 0;
                app.drop_gesture_done = false;
                app.dropped_hover_paths.clear();
            }
            if !app.dropped_hover_paths.contains(&path) {
                app.dropped_hover_paths.push(path);
            }
            Task::none()
        }
        window::Event::FileDropped(path) => {
            if app.drop_gesture_done || app.dropped_file_count >= 20 {
                return Task::none();
            }
            let mut paths = std::mem::take(&mut app.dropped_hover_paths);
            if paths.is_empty() {
                paths.push(path);
            }
            app.dropped_file_count = paths.len().min(20);
            paths.truncate(20);
            app.drop_gesture_done = true;
            Task::done(Msg::DropFiles(paths))
        }
        window::Event::FilesHoveredLeft => {
            app.dropped_file_count = 0;
            app.dropped_hover_paths.clear();
            app.drop_gesture_done = false;
            Task::none()
        }
        _ => Task::none(),
    }
}

/// Hides the window in the tray when the person asked for that, and quits otherwise.
fn close_main(app: &mut App, id: window::Id) -> Task<Msg> {
    let action = close_action(app.settings.close_behavior, false, app.tray_ready);
    if action == CloseAction::Quit {
        return super::request_quit(app);
    }
    app.window_visible = false;
    app.window_is_focused = false;
    tray_notice(app);
    Task::batch([
        focus_changed(app, false),
        window::set_mode(id, window::Mode::Hidden),
    ])
}

/// Whether the sign-in entry starts the window hidden.
pub(super) fn hides_at_login(settings: &Settings) -> bool {
    settings.start_hidden && settings.close_behavior == CloseBehavior::Tray
}

/// Rewrites an enabled sign-in entry after one of the choices behind it changed.
pub(super) fn refresh_login_entry(app: &App) -> Task<Msg> {
    match app.startup.filter(|state| state.enabled) {
        Some(state) => {
            super::startup::startup_hidden_set(hides_at_login(&app.settings), state.enabled)
        }
        None => Task::none(),
    }
}

pub(super) fn focus_changed(app: &mut App, focused: bool) -> Task<Msg> {
    app.window_focused = focused;
    if !focused {
        app.files.bottom_panel_drag_start = None;
        app.files.column_drag_start = None;
        if app.settings.catch_up {
            app.away_since = Some(std::time::Instant::now());
            app.away_worked.clear();
            app.away_unread.clear();
            app.away_limit_before = five_hour_limit(app);
            let blocked = app
                .panes
                .iter()
                .filter(|pane| pane.activity == Some(dawsha_status::rules::RuleState::Blocked))
                .map(|pane| (pane.snapshot.session, 0))
                .collect();
            app.away_needs_since = blocked;
            app.away_snapshot_seq = app
                .panes
                .iter()
                .map(|pane| (pane.snapshot.session, pane.snapshot.seq))
                .collect();
            app.away_watch_at = Some(std::time::Instant::now());
        }
        return Task::none();
    }
    let Some(since) = app.away_since.take() else {
        return Task::none();
    };
    let away = std::time::Instant::now().saturating_duration_since(since);
    app.away_watch_at = None;
    let away_ms = u64::try_from(away.as_millis()).unwrap_or(u64::MAX);
    if !app.settings.catch_up || away_ms < dawsha_system::away::AWAY_MIN_MS {
        app.away_worked.clear();
        app.away_unread.clear();
        app.away_limit_before = None;
        app.away_needs_since.clear();
        app.away_snapshot_seq.clear();
        return Task::none();
    }
    let now = away_ms;
    let sessions = app
        .panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some())
        .map(|pane| dawsha_system::away::CatchUpSession {
            pane_id: pane.snapshot.session.0.to_string(),
            name: pane.name.clone(),
            state: if pane.activity == Some(dawsha_status::rules::RuleState::Blocked) {
                dawsha_system::away::CatchUpState::Needs
            } else if pane.activity == Some(dawsha_status::rules::RuleState::Working) {
                dawsha_system::away::CatchUpState::Working
            } else if pane.ended() {
                dawsha_system::away::CatchUpState::Done
            } else {
                dawsha_system::away::CatchUpState::Idle
            },
            unread: app.away_unread.contains(&pane.snapshot.session)
                || app
                    .away_snapshot_seq
                    .get(&pane.snapshot.session)
                    .is_some_and(|seq| *seq != pane.snapshot.seq),
            since: app
                .away_needs_since
                .get(&pane.snapshot.session)
                .copied()
                .unwrap_or(away_ms),
            line: pane
                .snapshot
                .lines
                .last()
                .map_or_else(|| "No recent output.".to_string(), Clone::clone),
            worked: app.away_worked.contains(&pane.snapshot.session),
            ci_failed: app
                .pr_watch
                .states
                .get(&pane.snapshot.session.0.to_string())
                .filter(|state| state.phase == "failed")
                .map_or_else(String::new, dawsha_devops::watch_text::pr_line),
            changed: None,
        })
        .collect::<Vec<_>>();
    let rows = dawsha_system::away::catch_up_rows(&sessions, now);
    if dawsha_system::away::catch_up_wanted(away_ms, app.settings.catch_up, &rows) {
        let count = app.away_worked.len();
        let rows = rows
            .into_iter()
            .filter_map(|row| {
                row.pane_id
                    .parse::<u64>()
                    .ok()
                    .map(|session| super::CatchUpRow {
                        session: dawsha_core::ids::SessionId(session),
                        name: row.name,
                        label: row.label,
                        what: row.what,
                    })
            })
            .collect();
        let limit =
            dawsha_system::away::limit_sentence(app.away_limit_before, five_hour_limit(app));
        app.catch_up = Some(super::CatchUp {
            headline: dawsha_system::away::catch_up_headline(away_ms, count, &limit),
            rows,
        });
    }
    app.away_worked.clear();
    app.away_unread.clear();
    app.away_limit_before = None;
    app.away_needs_since.clear();
    app.away_snapshot_seq.clear();
    Task::none()
}

/// Applies Dawsha 1's five-second focus, lock, suspend and idle presence sample.
pub(super) fn away_poll(app: &mut App, facts: dawsha_system::away::AwayFacts) -> Task<Msg> {
    let facts = dawsha_system::away::AwayFacts {
        window_focused: app.window_is_focused,
        ..facts
    };
    let away = dawsha_system::away::is_away(facts) || !app.window_visible;
    if away {
        if app.away_since.is_none() && app.settings.catch_up {
            let task = focus_changed(app, false);
            // After a sleep the time away began before the PC woke, even to its lock screen.
            if facts.window_focused && (!facts.locked || facts.suspended) {
                let idle = std::time::Duration::from_secs(facts.idle_seconds);
                app.away_since = std::time::Instant::now()
                    .checked_sub(idle)
                    .or(app.away_since);
            }
            return task;
        }
        return Task::none();
    }
    if app.away_since.is_some() {
        app.window_focused = true;
        return focus_changed(app, true);
    }
    app.window_focused = facts.window_focused;
    Task::none()
}

fn five_hour_limit(app: &App) -> Option<f64> {
    let claude = app
        .panel
        .accounts
        .view
        .as_ref()
        .into_iter()
        .flat_map(|view| &view.rows)
        .flat_map(|row| &row.limits)
        .filter(|bar| bar.label == "5-hour")
        .map(|bar| bar.percent);
    let other = app
        .other_limits
        .known
        .as_ref()
        .into_iter()
        .flat_map(|known| [&known.codex, &known.agy])
        .flatten()
        .flat_map(|entry| &entry.windows)
        .filter(|window| window.key == "five_hour")
        .map(|window| window.percent);
    claude.chain(other).reduce(f64::max)
}

/// Records working agent sessions no more than once every four seconds during an absence.
pub(super) fn track_away_work(app: &mut App, now: std::time::Instant) {
    if app.away_since.is_none() || app.away_watch_at.is_some_and(|at| now < at) {
        return;
    }
    app.away_watch_at = Some(now + std::time::Duration::from_secs(4));
    app.away_unread.extend(app.panes.iter().filter_map(|pane| {
        app.away_snapshot_seq
            .get(&pane.snapshot.session)
            .is_some_and(|seq| *seq != pane.snapshot.seq)
            .then_some(pane.snapshot.session)
    }));
    let elapsed = app
        .away_since
        .map(|since| {
            u64::try_from(now.saturating_duration_since(since).as_millis()).unwrap_or(u64::MAX)
        })
        .unwrap_or(0);
    let blocked = app
        .panes
        .iter()
        .filter(|pane| pane.activity == Some(dawsha_status::rules::RuleState::Blocked))
        .map(|pane| pane.snapshot.session)
        .collect::<std::collections::HashSet<_>>();
    app.away_needs_since
        .retain(|session, _| blocked.contains(session));
    for session in blocked {
        app.away_needs_since.entry(session).or_insert(elapsed);
    }
    app.away_worked.extend(
        app.panes
            .iter()
            .filter(|pane| {
                pane.kind.agent().is_some()
                    && pane.activity == Some(dawsha_status::rules::RuleState::Working)
            })
            .map(|pane| pane.snapshot.session),
    );
}

/// Stops the Missions engine before the app exits.
pub(super) fn quit(app: &mut App) -> Task<Msg> {
    save_mini_bounds(app);
    super::drawer::close_all(app);
    super::restore::flush(app);
    super::notebook::flush(app);
    // A closing window answers every waiting agent request with Deny.
    app.http_agents.hub.close_all();
    super::files::review::keep_typed(app);
    let store = app.local_history.clone();
    let mut records = app.local_history_queue.clone();
    if let Some(current) = app.local_history_current.clone() {
        records.push_front(current);
    }
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                for record in records {
                    store.record(
                        &record.0,
                        &record.1,
                        &record.2,
                        dawsha_files::RecordOptions {
                            source: dawsha_files::HistorySource::You,
                            by: None,
                            label: Some("Saved".to_string()),
                            at: None,
                        },
                    );
                }
                store.flush()
            })
            .join()
            .map_err(|_| "Local History could not finish saving.".to_string())?
        },
        Msg::QuitHistoryFlushed,
    )
}

pub(super) fn quit_finished(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    if let Err(error) = result {
        app.status = format!("Local History could not be saved: {error}");
    }
    app.services.runtime.stop_container_log();
    close_engine(app);
    if let Some(sender) = &app.remote_command_sender {
        let _ = sender.send(crate::remote_service::RemoteCommand::Shutdown);
    }
    super::update::install_on_quit(app);
    app.orchestrator.flush();
    if let Some(link) = app.link.as_ref() {
        link.flush();
    }
    iced::exit()
}

fn mini_event(app: &mut App, id: window::Id, event: window::Event) -> Task<Msg> {
    match event {
        window::Event::Moved(to) => mini_moved(app, to),
        window::Event::Resized(size) if size.width > 0.0 && size.height > 0.0 => {
            let folded = app.settings.mini_folded;
            remember(app, |b| MiniBounds {
                width: size.width,
                height: mini::kept_height(b.height, size.height, folded),
                ..b
            })
        }
        window::Event::CloseRequested => {
            // Only the place is wanted: the window is going.
            let _ = catch_up(app, id);
            save_mini_bounds(app);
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

/// Keeps the new place at once and writes it when the window has rested, not at every step of a drag.
fn remember(app: &mut App, change: impl FnOnce(MiniBounds) -> MiniBounds) -> Task<Msg> {
    let current = app
        .settings
        .mini_bounds
        .unwrap_or_else(|| mini::bounds_of(Point::ORIGIN, mini::DEFAULT_SIZE));
    let next = change(current);
    if app.settings.mini_bounds == Some(next) {
        return Task::none();
    }
    app.settings.mini_bounds = Some(next);
    app.mini.moves = app.mini.moves.wrapping_add(1);
    let moves = app.mini.moves;
    crate::work::perform(tokio::time::sleep(SETTLE), move |()| {
        Msg::Mini(MiniMsg::Rested(moves))
    })
}

fn mini_moved(app: &mut App, to: Point) -> Task<Msg> {
    // A minimised window reports a place far off every screen, which is not one to remember.
    if to.x <= PARKED || to.y <= PARKED {
        return Task::none();
    }
    remember(app, |b| MiniBounds {
        x: to.x,
        y: to.y,
        ..b
    })
}

/// The Mini window's latest place, which moves after the first do not report.
fn catch_up(app: &mut App, id: window::Id) -> Task<Msg> {
    crate::wake::moved_to(id).map_or_else(Task::none, |to| mini_moved(app, to))
}

/// The Mini window has been still for a moment, or is still on the move: then its place is taken again later.
pub(super) fn mini_rested(app: &mut App) -> Task<Msg> {
    let moves = app.mini.moves;
    let again = app
        .mini_window
        .map_or_else(Task::none, |id| catch_up(app, id));
    if app.mini.moves == moves {
        save_mini_bounds(app);
    }
    again
}

/// Writes the Mini window's place if it changed since it was last written.
pub(super) fn save_mini_bounds(app: &mut App) {
    if std::mem::take(&mut app.mini.moves) > 0 {
        super::prefs::save_now(app);
    }
}

#[cfg(windows)]
fn set_mini_checked(open: bool) {
    crate::tray::set_mini_checked(open);
}

#[cfg(not(windows))]
fn set_mini_checked(_open: bool) {}
