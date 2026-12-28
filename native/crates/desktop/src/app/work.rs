//! The Work page's messages. Reads run off the window's thread, only while the page is on screen; a late answer for
//! an older period is dropped, and a failed read keeps the last report.

use super::delivery::delivery_show;
use super::prefs::change_settings;
use super::{update, App, Layout, Msg};
use crate::home_data::work_service;
use crate::services::now_millis;
use crate::work_load::{load_work, WorkRequest};
use crate::work_notes::TicketNote;
use crate::work_ui::{
    TicketEdit, WorkMode, WorkMsg as Wm, NAME_ID, OPEN_FAILED, READ_FAILED, SEARCH_ID,
};
use dawsha_agents::scan::Resumable;
use dawsha_recap::work_dashboard::{WorkPeriod, MAX_STEPS_BACK};
use iced::widget::operation;
use iced::Task;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// How often the page is read again while it shows.
const EVERY: Duration = Duration::from_secs(30);
/// How long the "Copied" note stays.
const COPIED_FOR: Duration = Duration::from_secs(4);

/// The Work page opened.
pub(super) fn show(app: &mut App) -> Task<Msg> {
    let read = read(app);
    if app.work.mode == WorkMode::Pulls {
        return Task::batch([read, delivery_show(app)]);
    }
    if app.work.mode == WorkMode::Releases {
        return Task::batch([read, super::release::show(app)]);
    }
    read
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app
        .work
        .copied
        .is_some_and(|(_, at)| now.saturating_duration_since(at) >= COPIED_FOR)
    {
        app.work.copied = None;
    }
    let releases = super::release::tick(app, now);
    let due = app.layout == Layout::Delivery
        && !app.work.loading
        && app
            .work
            .read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= EVERY);
    if due {
        return Task::batch([releases, read(app)]);
    }
    releases
}

/// Starts a read of the shown period; an earlier one still running is then ignored.
fn read(app: &mut App) -> Task<Msg> {
    app.work.request += 1;
    app.work.loading = true;
    app.work.read_at = Some(Instant::now());
    let request = app.work.request;
    if app.home.work.is_none() {
        app.home.work = work_service(app.locations.sessions.clone(), app.locations.usage.as_ref())
            .map(Arc::new);
    }
    let service = app.home.work.clone();
    let mut folders = app.settings.recent_folders.clone();
    if let Some(current) = app.settings.folder.as_ref() {
        if !folders
            .iter()
            .any(|folder| crate::recent::same(folder, current))
        {
            folders.insert(0, current.clone());
        }
    }
    let input = WorkRequest {
        period: app.work.period,
        offset: app.work.offset,
        folders,
        names: app.settings.project_names.clone(),
        history: app
            .locations
            .usage
            .as_ref()
            .map(|usage| usage.history.clone()),
        now: now_millis(),
    };
    crate::work::perform(
        async move { load_work(service.as_deref(), &input) },
        move |load| {
            Msg::Work(Wm::Loaded {
                request,
                load: Box::new(load),
            })
        },
    )
}

/// Another period: its report is not the one on screen.
fn show_period(app: &mut App, period: WorkPeriod, offset: i64) -> Task<Msg> {
    app.work.period = period;
    app.work.offset = offset;
    app.work.read = None;
    app.work.error = None;
    read(app)
}

fn copy(text: String) -> Task<Msg> {
    crate::work::perform(
        async move {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(text))
                .is_ok()
        },
        |done| Msg::Work(Wm::Copied(done)),
    )
}

fn open(app: &mut App, id: &str) -> Task<Msg> {
    let found = app.work.read.as_ref().and_then(|read| {
        let item = read.report.items.iter().find(|item| item.id == id)?;
        Some((item.clone(), read.folders.get(id)?.clone()))
    });
    let session = id.split_once(':').map(|(_, session)| session.to_string());
    let (Some((item, folder)), Some(session)) = (found, session) else {
        app.work.error = Some(OPEN_FAILED);
        return Task::none();
    };
    if !dawsha_core::local_path::is_local(std::path::Path::new(&folder)) {
        app.work.error = Some(OPEN_FAILED);
        return Task::none();
    }
    app.layout = match app.settings.sessions.layout {
        Layout::Panel => Layout::Panel,
        _ => Layout::Grid,
    };
    super::panes::resize_all(app);
    update(
        app,
        Msg::Resume(super::resume::ResumeEntry {
            folder,
            session: Resumable {
                agent: item.agent,
                id: session,
                title: item.title,
                modified: SystemTime::UNIX_EPOCH,
            },
        }),
    )
}

fn save_note(app: &mut App, note: Option<TicketNote>) {
    let Some(edit) = app.work.edit.as_mut() else {
        return;
    };
    let note = note.unwrap_or_else(|| TicketNote {
        name: edit.name.clone(),
        link: edit.link.clone(),
    });
    match app.settings.ticket_notes.set(&edit.key, &note) {
        Ok(notes) => {
            app.work.edit = None;
            change_settings(app, |settings| settings.ticket_notes = notes);
        }
        Err(error) => edit.error = Some(error),
    }
}

pub(super) fn work_update(app: &mut App, message: Wm) -> Task<Msg> {
    match message {
        Wm::Period(period) => {
            if period != app.work.period {
                return show_period(app, period, 0);
            }
        }
        Wm::Step(by) => {
            let offset = (app.work.offset + by).clamp(-MAX_STEPS_BACK, 0);
            if offset != app.work.offset {
                return show_period(app, app.work.period, offset);
            }
        }
        Wm::Mode(mode) => {
            app.work.mode = mode;
            app.work.edit = None;
            if mode == WorkMode::Pulls {
                return delivery_show(app);
            }
            if mode == WorkMode::Releases {
                return super::release::show(app);
            }
        }
        Wm::Refresh => return read(app),
        Wm::Loaded { request, load } => {
            if request != app.work.request {
                return Task::none();
            }
            app.work.loading = false;
            if let Ok(recap) = load.recap {
                app.work.recap = Some(recap);
            }
            match load.report {
                Ok(read) => {
                    app.work.read = Some(read);
                    app.work.error = None;
                }
                Err(_) => app.work.error = Some(READ_FAILED),
            }
        }
        Wm::Search(text) => app.work.search = text,
        Wm::ClearSearch => {
            app.work.search.clear();
            return operation::focus(SEARCH_ID);
        }
        Wm::Project(project) => {
            if let Some(id) = project.as_deref() {
                let name = app.work.read.as_ref().and_then(|read| {
                    read.report
                        .projects
                        .iter()
                        .find(|row| row.project_id == id)
                        .map(|row| row.project.clone())
                });
                if let Some(name) = name {
                    app.work.project_label = name;
                }
            }
            app.work.project = project;
        }
        Wm::CopySummary => {
            if let Some(text) = app
                .work
                .summary_text(&app.settings.ticket_notes, now_millis())
            {
                return copy(text);
            }
        }
        Wm::CopyRecap => {
            if let Some(recap) = app.work.recap.as_ref() {
                return copy(dawsha_recap::work_recap::format_recap_text(recap));
            }
        }
        Wm::Copied(done) => app.work.copied = Some((done, Instant::now())),
        Wm::DismissCopied => app.work.copied = None,
        Wm::Open(id) => return open(app, &id),
        Wm::Edit(key) => {
            if app.work.edit.as_ref().is_some_and(|edit| edit.key == key) {
                app.work.edit = None;
                return Task::none();
            }
            let (name, link) = app.settings.ticket_notes.get(&key).unwrap_or(("", ""));
            app.work.edit = Some(TicketEdit {
                name: name.to_string(),
                link: link.to_string(),
                key,
                error: None,
            });
            return operation::focus(NAME_ID);
        }
        Wm::CancelEdit => app.work.edit = None,
        Wm::Name(name) => {
            if let Some(edit) = app.work.edit.as_mut() {
                edit.name = name.chars().take(120).collect();
            }
        }
        Wm::Link(link) => {
            if let Some(edit) = app.work.edit.as_mut() {
                edit.link = link;
            }
        }
        Wm::Save => save_note(app, None),
        Wm::Clear => save_note(app, Some(TicketNote::default())),
        Wm::Unfold(key) => {
            if !app.work.unfolded.remove(&key) {
                app.work.unfolded.insert(key);
            }
        }
        Wm::OpenLink(link) => {
            if let Err(error) = crate::external::open_web_url(&link) {
                app.status = error;
            }
        }
    }
    Task::none()
}
