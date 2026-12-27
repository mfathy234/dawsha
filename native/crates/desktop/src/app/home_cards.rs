//! What the Home cards do: the to-dos, the day's note and its copies, the focus timer and picking up a conversation.

use super::home::{home_read, pr_read};
use super::panel::accounts_refresh;
use super::prefs::change_settings;
use super::resume::{scan, ResumeEntry};
use super::{update, App, Msg};
use crate::home::{card_state, CardState};
use crate::home_summary::{self as summary, DayFacts};
use crate::home_todos as todos;
use crate::home_todos::HomeTodo;
use crate::services::now_millis;
use dawsha_recap::work_dashboard::active_ms;
use iced::widget::text_editor;
use iced::Task;
use std::time::{Duration, Instant};

const RESUME_EVERY: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
pub enum HomeCardMsg {
    TodoDraft(String),
    /// Open or close the project menu of the new to-do.
    TodoMenu,
    TodoProject(Option<String>),
    TodoAdd,
    TodoToggle(String),
    TodoRemove(String),
    TodoClearDone,
    Note(text_editor::Action),
    CopySummary,
    CopyStandup,
    Copied(bool),
    FocusToggle,
    FocusReset,
    FocusSkip,
    ResumeLoaded(Vec<ResumeEntry>),
    Reload,
    /// Read the pull requests again after a failed read.
    RetryPrs,
    /// Ask the accounts for their limits again after a failed ask.
    RetryLimits,
    /// Open the New session menu for this project.
    StartIn(String),
    /// Open Resume narrowed to this project.
    ResumeIn(String),
}

pub(super) fn update_cards(app: &mut App, message: HomeCardMsg) -> Task<Msg> {
    match message {
        HomeCardMsg::TodoDraft(text) => {
            if text.chars().count() <= 300 {
                app.home.cards.todo_draft = text;
            }
        }
        HomeCardMsg::TodoMenu => app.home.cards.todo_menu = !app.home.cards.todo_menu,
        HomeCardMsg::TodoProject(project) => {
            app.home.cards.todo_menu = false;
            app.home.cards.todo_project = project;
        }
        HomeCardMsg::TodoAdd => {
            let project = app.home.cards.todo_project.clone();
            let next = todos::added(
                &app.settings.home_todos,
                &app.home.cards.todo_draft,
                project,
                now_millis(),
            );
            if next.len() != app.settings.home_todos.len() {
                app.home.cards.todo_draft.clear();
                change_settings(app, |settings| settings.home_todos = next);
            }
        }
        HomeCardMsg::TodoToggle(id) => change_settings(app, |settings| {
            settings.home_todos = todos::toggled(&settings.home_todos, &id);
        }),
        HomeCardMsg::TodoRemove(id) => {
            return remove_todos(app, |held| todos::removed(held, &id));
        }
        HomeCardMsg::TodoClearDone => return remove_todos(app, todos::without_done),
        HomeCardMsg::Note(action) => note_edit(app, action),
        HomeCardMsg::CopySummary => return copy(summary_text(app)),
        HomeCardMsg::CopyStandup => return copy(standup_text(app)),
        HomeCardMsg::Copied(done) => {
            app.status = if done {
                "Copied".to_string()
            } else {
                "Could not copy. Try again.".to_string()
            };
        }
        HomeCardMsg::FocusToggle => app.home.focus = app.home.focus.start_or_pause(now_millis()),
        HomeCardMsg::FocusReset => app.home.focus = app.home.focus.reset(app.home.focus.on_break),
        HomeCardMsg::FocusSkip => app.home.focus = app.home.focus.reset(!app.home.focus.on_break),
        HomeCardMsg::ResumeLoaded(entries) => {
            app.home.cards.resume_loading = false;
            app.home.cards.resume = Some(entries);
        }
        HomeCardMsg::Reload => return home_read(app),
        HomeCardMsg::RetryPrs => {
            app.home.pr_gate = Default::default();
            return pr_read(app);
        }
        HomeCardMsg::RetryLimits => accounts_refresh(app, true),
        HomeCardMsg::StartIn(folder) => {
            change_settings(app, |settings| settings.folder = Some(folder));
            return update(app, Msg::ToggleNew);
        }
        HomeCardMsg::ResumeIn(folder) => {
            let opened = update(app, Msg::ToggleResume);
            return Task::batch([opened, update(app, Msg::ResumeProject(Some(folder)))]);
        }
    }
    Task::none()
}

/// Takes items off the list and releases the drawings they leave behind.
fn remove_todos(app: &mut App, change: impl FnOnce(&[HomeTodo]) -> Vec<HomeTodo>) -> Task<Msg> {
    let next = change(&app.settings.home_todos);
    let gone = crate::drawing::lifecycle::gone(&app.settings.home_todos, &next);
    change_settings(app, |settings| settings.home_todos = next);
    super::drawing::release(app, gone)
}

fn copy(text: String) -> Task<Msg> {
    crate::work::perform(
        async move {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(text))
                .is_ok()
        },
        |done| Msg::HomeCard(HomeCardMsg::Copied(done)),
    )
}

/// The note on screen is today's; a new day starts from what was saved for it.
pub(super) fn sync_note(app: &mut App) {
    let today = summary::day_key(now_millis());
    if app.home.cards.note_day != today {
        let saved = app.settings.home_notes.get(&today);
        app.home.cards.note = text_editor::Content::with_text(saved.map_or("", String::as_str));
        app.home.cards.note_day = today;
    }
}

fn note_edit(app: &mut App, action: text_editor::Action) {
    let edits = action.is_edit();
    app.home.cards.note.perform(action);
    if !edits {
        return;
    }
    let text = app.home.cards.note.text();
    let text = text.trim_end_matches('\n').to_string();
    if text.chars().count() > todos::NOTE_MAX {
        app.status = "A note holds 4,000 characters; the rest is not saved.".to_string();
    }
    let day = app.home.cards.note_day.clone();
    change_settings(app, |settings| {
        settings.home_notes = todos::noted(&settings.home_notes, &day, &text);
    });
}

/// Today's facts, from the recap, this week's report and the open sessions.
pub(crate) fn day_facts(app: &App) -> DayFacts {
    let now = now_millis();
    let start = crate::home_day::day_start(now);
    let recap = app.home.recap.as_ref();
    let items = app
        .home
        .reports
        .as_ref()
        .map_or(&[][..], |reports| &reports[1].items[..]);
    let states = app
        .panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some())
        .map(|pane| card_state(pane.activity, pane.ended()))
        .collect::<Vec<_>>();
    DayFacts {
        total_ms: recap.map_or(0, |recap| recap.total_ms),
        sessions: recap.map_or(0, |recap| recap.rows.len()),
        projects: summary::project_shares(
            recap
                .into_iter()
                .flat_map(|recap| &recap.rows)
                .map(|row| (row.project.as_str(), row.active_ms)),
        ),
        files: recap.map_or(0, |recap| recap.total_files),
        added: recap.map_or(0, |recap| recap.total_added),
        removed: recap.map_or(0, |recap| recap.total_removed),
        cost_usd: recap.and_then(|recap| recap.total_cost_usd),
        bounds: summary::day_bounds(items, start, now)
            .map(|(first, last)| (clock_text(first), clock_text(last))),
        needs: states.iter().filter(|s| **s == CardState::Needs).count(),
        working: states.iter().filter(|s| **s == CardState::Working).count(),
    }
}

fn clock_text(at: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(at)
        .single()
        .map_or_else(String::new, |at| at.format("%H:%M").to_string())
}

fn summary_text(app: &App) -> String {
    let date = chrono::Local::now().format("%A, %b %-d");
    let mut lines = vec![format!("Day summary · {date}"), String::new()];
    lines.extend(summary::sentences(&day_facts(app)));
    let note = app.home.cards.note.text();
    if !note.trim().is_empty() {
        lines.extend([String::new(), "Notes".to_string(), note.trim().to_string()]);
    }
    lines.join("\n")
}

fn standup_text(app: &App) -> String {
    let now = now_millis();
    let rows = |index: usize, end: i64| {
        let Some(report) = app.home.reports.as_ref().map(|reports| &reports[index]) else {
            return Vec::new();
        };
        let from = if index == 1 {
            crate::home_day::day_start(now)
        } else {
            report.start
        };
        let mut rows = report
            .items
            .iter()
            .map(|item| {
                (
                    item.title.clone(),
                    item.project.clone(),
                    active_ms(item, from, end.min(report.end)),
                )
            })
            .filter(|row| row.2 > 0)
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| std::cmp::Reverse(row.2));
        rows
    };
    summary::standup(
        &rows(0, i64::MAX),
        &rows(1, now),
        &app.home.cards.note.text(),
        day_facts(app).needs,
    )
}

/// Runs out the focus blocks on every page, and reads past conversations while their card is on Home.
pub(super) fn tick(app: &mut App) -> Task<Msg> {
    if let Some((next, words)) = app.home.focus.finished(now_millis()) {
        app.home.focus = next;
        app.status = words.to_string();
    }
    if app.layout != super::Layout::Home {
        return Task::none();
    }
    sync_note(app);
    let wanted = app
        .settings
        .home_layout
        .widgets
        .iter()
        .any(|widget| ["resume", "welcome", "day", "needs"].contains(&widget.id.as_str()));
    let stale = app
        .home
        .cards
        .resume_at
        .is_none_or(|at| at.elapsed() >= RESUME_EVERY);
    if !wanted || !stale || app.home.cards.resume_loading {
        return Task::none();
    }
    app.home.cards.resume_loading = true;
    app.home.cards.resume_at = Some(Instant::now());
    let folders = app.settings.recent_folders.clone();
    crate::work::perform(async move { scan(&folders).0 }, |entries| {
        Msg::HomeCard(HomeCardMsg::ResumeLoaded(entries))
    })
}
