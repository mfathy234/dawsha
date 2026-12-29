//! Home's messages: reloading the recap, the usage and the pull requests off the window's thread, at most every
//! `REFRESH_EVERY` (and `PR_REFRESH_EVERY`) while Home shows, typing a quick reply into a waiting session, and opening a
//! session's pane from its card.

use super::home_arrange::arrange;
use super::panel::accounts_refresh;
use super::panes::resize_all;
use super::prefs::change_settings;
use super::{update, App, Layout, Msg};
use crate::companion_prefs::{clock_minutes, PipChange};
use crate::home_data::{load_home, work_service, HomeLoad};
use crate::home_pr_load::{load_pull_requests, PrLoad};
use crate::pane::Kind;
use crate::services::now_millis;
use iced::Task;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often Home asks the accounts for their limits while it shows.
const LIMITS_EVERY: Duration = Duration::from_secs(60);

/// What the person does on the board itself.
#[derive(Debug, Clone)]
pub enum HomeBoardMsg {
    /// Customize, or Done.
    Customize(bool),
    /// Ask before going back to the Board preset.
    Reset,
    /// Ask before taking the cards of a preset.
    Preset(&'static str),
    /// Yes to the open question.
    ConfirmAsk,
    CancelAsk,
    /// Put back what the last change replaced.
    Undo,
    DismissUndo,
    /// "Open Home at start".
    OpenOnStart(bool),
    /// Pick the next or the previous card for the keys, or none.
    Select(i32),
    Deselect,
    /// Move the picked card this many places.
    Step(i32),
    /// Make the picked card this many columns and rows larger.
    Grow(i32, i32),
    /// Comfortable or compact rows.
    Compact(bool),
    /// This card's corner was taken.
    ResizeStart(&'static str),
    /// The corner is this many columns and rows from where it was taken.
    ResizeBy(i32, i32),
    ResizeEnd,
    /// Open the Scheduled view of Work.
    ManageSchedules,
    /// Show this card.
    Add(&'static str),
    /// Hide this card.
    Remove(&'static str),
    /// This card was taken by its handle.
    Drag(&'static str),
    /// The dragged card is over this one.
    Over(&'static str),
    /// The dragged card was let go.
    Drop,
    /// Open or close the day's agent menu.
    DayMenu(bool),
    /// Narrow the day to one agent, or show all.
    DayAgent(Option<Kind>),
    /// Open "Customize Pip".
    CustomizePip,
    ClosePip,
    Pip(PipChange),
    /// The quiet hours as typed: from, to.
    QuietTime(bool, String),
}

/// Applies what was done on the board.
pub(super) fn home_board_update(app: &mut App, message: HomeBoardMsg) -> Task<Msg> {
    match message {
        HomeBoardMsg::Compact(compact) => change_settings(app, |settings| {
            settings.home_layout.compact = compact;
        }),
        HomeBoardMsg::OpenOnStart(on) => change_settings(app, |settings| {
            settings.home_layout.open_on_start = on;
        }),
        HomeBoardMsg::ManageSchedules => {
            app.work.mode = crate::work_ui::WorkMode::Scheduled;
            return update(app, Msg::SetLayout(Layout::Delivery));
        }
        message @ (HomeBoardMsg::Customize(_)
        | HomeBoardMsg::Reset
        | HomeBoardMsg::Preset(_)
        | HomeBoardMsg::ConfirmAsk
        | HomeBoardMsg::CancelAsk
        | HomeBoardMsg::Undo
        | HomeBoardMsg::DismissUndo
        | HomeBoardMsg::Add(_)
        | HomeBoardMsg::Remove(_)
        | HomeBoardMsg::ResizeStart(_)
        | HomeBoardMsg::ResizeBy(..)
        | HomeBoardMsg::ResizeEnd
        | HomeBoardMsg::Drag(_)
        | HomeBoardMsg::Over(_)
        | HomeBoardMsg::Drop
        | HomeBoardMsg::Select(_)
        | HomeBoardMsg::Deselect
        | HomeBoardMsg::Step(_)
        | HomeBoardMsg::Grow(..)) => arrange(app, message),
        HomeBoardMsg::DayMenu(open) => app.home.board.day_menu = open,
        HomeBoardMsg::DayAgent(agent) => {
            app.home.board.day_agent = agent;
            app.home.board.day_menu = false;
        }
        HomeBoardMsg::CustomizePip => {
            let pip = &app.settings.pip;
            app.home.board.pip_dialog = Some((pip.quiet_from.clone(), pip.quiet_to.clone()));
        }
        HomeBoardMsg::ClosePip => app.home.board.pip_dialog = None,
        HomeBoardMsg::Pip(change) => {
            let together = matches!(change, PipChange::With(_) | PipChange::Bond(_));
            let before = app.settings.pip.who;
            change_settings(app, |settings| {
                settings.pip = settings.pip.changed(change);
            });
            if app.settings.pip.who != before {
                super::pip_play::arrived(app);
            }
            if together {
                super::pip_play::scene_now(app);
            }
        }
        HomeBoardMsg::QuietTime(from, typed) => {
            let typed: String = typed.chars().take(5).collect();
            let valid = clock_minutes(&typed).is_some();
            if let Some(draft) = app.home.board.pip_dialog.as_mut() {
                *(if from { &mut draft.0 } else { &mut draft.1 }) = typed.clone();
            }
            if valid {
                change_settings(app, |settings| {
                    let pip = &mut settings.pip;
                    *(if from {
                        &mut pip.quiet_from
                    } else {
                        &mut pip.quiet_to
                    }) = typed;
                });
            }
        }
    }
    Task::none()
}

/// Reloads Home's data unless a reload is already running.
pub(super) fn home_read(app: &mut App) -> Task<Msg> {
    if app.home.loading {
        return Task::none();
    }
    app.home.loading = true;
    app.home.gate.mark(Instant::now());
    if app.home.work.is_none() {
        app.home.work = work_service(app.locations.sessions.clone(), app.locations.usage.as_ref())
            .map(Arc::new);
    }
    let work = app.home.work.clone();
    let usage = app.locations.usage.clone();
    let folders = app.settings.recent_folders.clone();
    let selected_icons = app.settings.project_icons.clone();
    let now = now_millis();
    let at = Instant::now();
    let reports_due =
        crate::home_data::reports_due(at, app.home.report_requested_at, app.home.reports.is_some());
    for (index, due) in reports_due.iter().copied().enumerate() {
        if due {
            app.home.report_requested_at[index] = Some(at);
        }
    }
    let cached_reports = app.home.reports.clone();
    crate::work::perform(
        async move {
            load_home(
                work.as_deref(),
                usage.as_ref(),
                now,
                &folders,
                cached_reports.as_ref(),
                reports_due,
                &selected_icons,
            )
        },
        |load| Msg::HomeLoaded(Box::new(load)),
    )
}

/// Reads the open pull requests unless a read is already running or the last one is less than a minute old.
pub(super) fn pr_read(app: &mut App) -> Task<Msg> {
    let now = Instant::now();
    if app.home.pr_loading || !app.home.pr_gate.due(now) {
        return Task::none();
    }
    app.home.pr_loading = true;
    app.home.pr_gate.mark(now);
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    let folders = app.settings.recent_folders.clone();
    crate::work::perform(
        async move { load_pull_requests(user_data.as_deref(), &folders) },
        Msg::HomePrLoaded,
    )
}

/// Home was opened: its recap, usage and pull requests are read now, and the accounts' limits are asked for.
pub(super) fn home_show(app: &mut App) -> Task<Msg> {
    let reads = home_read(app);
    let prs = pr_read(app);
    limits_refresh(app, Instant::now());
    Task::batch([reads, prs])
}

/// Reloads Home on the tick when it is showing: the recap and usage every few seconds, the pull requests and the limits
/// on their own minute.
pub(super) fn home_tick(app: &mut App) -> Task<Msg> {
    if app.layout != Layout::Home {
        return Task::none();
    }
    let now = Instant::now();
    if app
        .home
        .board
        .undo
        .as_ref()
        .is_some_and(|undo| now >= undo.until)
    {
        app.home.board.undo = None;
    }
    let reads = if app.home.gate.due(now) {
        home_read(app)
    } else {
        Task::none()
    };
    let prs = pr_read(app);
    limits_refresh(app, now);
    Task::batch([reads, prs])
}

/// Asks the accounts for their limits when the last ask is a minute old or more and no change is running.
fn limits_refresh(app: &mut App, now: Instant) {
    let due = !app.panel.accounts.busy
        && app
            .panel
            .accounts
            .refreshed_at
            .is_none_or(|at| now.duration_since(at) >= LIMITS_EVERY);
    if due {
        accounts_refresh(app, false);
    }
}

/// A reload finished: each of the recap, the timeline and the usage takes its new data or keeps its error.
pub(super) fn home_loaded(app: &mut App, load: HomeLoad) {
    app.home.loading = false;
    match load.recap {
        Ok(recap) => {
            app.home.recap = Some(recap);
            app.home.recap_error = None;
        }
        Err(error) => app.home.recap_error = Some(error),
    }
    match load.day {
        Ok(items) => {
            app.home.day = items;
            app.home.day_error = None;
        }
        Err(error) => app.home.day_error = Some(error),
    }
    match load.usage {
        Ok(usage) => {
            app.home.usage = Some(usage);
            app.home.usage_error = None;
        }
        Err(error) => app.home.usage_error = Some(error),
    }
    app.home.project_groups = load.project_groups;
    app.home.icon_paths.extend(load.icon_paths);
    match load.detected_icons {
        Ok(icons) => {
            app.home.detected_icons = icons;
            app.home.icons_error = None;
        }
        Err(error) => app.home.icons_error = Some(error),
    }
    reports_loaded(app, load.reports);
}

/// Applies the reports for yesterday, this week, and last week.
pub(super) fn reports_loaded(
    app: &mut App,
    result: Result<[dawsha_recap::work_dashboard::WorkReport; 3], String>,
) {
    match result {
        Ok(reports) => {
            app.home.reports = Some(reports);
            app.home.reports_error = None;
        }
        Err(error) => {
            app.home.reports_error = Some(error);
            app.home.report_requested_at = [None; 3];
        }
    }
}

/// Opens the project icon picker and validates the result off the window thread.
pub(super) fn pick_project_icon(app: &mut App, folder: String) -> Task<Msg> {
    if !app.settings.project_folders().contains(&folder) {
        return Task::none();
    }
    let project_folder = folder.clone();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose a project icon")
                .set_directory(&project_folder)
                .add_filter("Images", &["png", "svg", "ico", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            crate::project_icons::validate_project_icon(
                &project_folder,
                &file.path().to_string_lossy(),
            )
            .map(Some)
        },
        move |result| Msg::ProjectIconPicked { folder, result },
    )
}

/// Saves a validated icon only while its project is still in the recent folder list.
pub(super) fn project_icon_picked(
    app: &mut App,
    folder: &str,
    result: Result<Option<String>, String>,
) {
    if !app
        .settings
        .project_folders()
        .iter()
        .any(|known| known == folder)
    {
        return;
    }
    match result {
        Ok(Some(path)) => {
            super::project_care::icon_chosen(app, folder);
            change_settings(app, |settings| {
                settings.project_icons.insert(folder.to_string(), path);
            });
        }
        Ok(None) => {}
        Err(error) => app.status = error,
    }
}

/// Uses the project's detected icon again by clearing its saved choice.
pub(super) fn use_detected_project_icon(app: &mut App, folder: &str) {
    if app
        .settings
        .project_folders()
        .iter()
        .any(|known| known == folder)
    {
        app.home.icon_paths.remove(folder);
        change_settings(app, |settings| {
            settings.project_icons.remove(folder);
        });
    }
}

/// The pull request read finished.
pub(super) fn pr_loaded(app: &mut App, load: PrLoad) {
    app.home.pr_loading = false;
    app.home.pr = Some(load);
}

/// A session card was clicked: its pane opens in the grid and takes the focus.
pub(super) fn home_open(app: &mut App, pane: usize) -> Task<Msg> {
    if pane >= app.panes.len() {
        return Task::none();
    }
    app.layout = match app.settings.sessions.layout {
        Layout::Panel => Layout::Panel,
        _ => Layout::Grid,
    };
    resize_all(app);
    update(app, Msg::Focus(pane))
}
