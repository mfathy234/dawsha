//! What the cost views do: the chosen view, day, session and release, "Tell me early", and the reads behind them.

use super::usage::{projects, service};
use super::{PageMsg, UsageMsg};
use crate::app::project_care::parse_amount;
use crate::app::{change_settings, App, Msg};
use crate::cost_page;
use crate::format::format_usd;
use crate::missions_ui::quota;
use crate::services::now_millis;
use crate::tell_early::{outlook, Outlook};
use dawsha_cli::Reply;
use dawsha_system::NotificationText;
use dawsha_usage::agent::Project;
use dawsha_usage::ledger::{range_cost, Release};
use dawsha_usage::time::{date_key, local_at, local_midnight, monday_of};
use dawsha_usage::window::RangeWindow;
use iced::Task;
use serde_json::Value;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// The id of the amount field.
pub const AMOUNT_ID: &str = "cost-amount";
/// How often the week's spending and the limits are looked at.
const TELL_EVERY: Duration = Duration::from_secs(5 * 60);

/// The three views of the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CostTab {
    #[default]
    Overview,
    Sessions,
    Releases,
}

#[derive(Debug, Clone)]
pub enum CostMsg {
    Tab(CostTab),
    /// A day (or hour) bar was pressed.
    Day(String),
    Session(usize),
    /// The project whose releases are shown.
    Project(String),
    ReleasesRead(u64, Result<Vec<Release>, String>),
    Release(usize),
    WarnProject(bool),
    WarnLimits(bool),
    /// Open the amount dialog.
    AskAmount,
    Amount(String),
    SaveAmount,
    /// The `cost_report` tool's answer is ready.
    Report(Result<Value, String>, Sender<Reply>),
    /// Each project's name and what it used this week.
    Week(Result<Vec<(String, String, f64)>, String>),
    /// Show the releases of the project in this folder.
    OpenRelease(String),
    ReleaseCost(String, Option<f64>),
    AwayCost((i64, i64), Option<f64>),
}

#[derive(Default)]
pub struct CostState {
    pub tab: CostTab,
    /// The pressed bar; the latest one with use when none was.
    pub day: Option<String>,
    pub session: usize,
    pub project: Option<String>,
    pub releases: Option<Result<Vec<Release>, String>>,
    pub release: usize,
    /// The amount being typed, while its dialog is open.
    pub typing: Option<String>,
    pub(super) links: super::cost_links::Links,
    request: u64,
    due: Option<Instant>,
    reading_week: bool,
}

pub(super) fn send(message: CostMsg) -> Msg {
    Msg::Page(PageMsg::Usage(UsageMsg::Cost(message)))
}

/// The project the releases view shows: the chosen one, else the one that used most in the range.
pub fn release_project(app: &App) -> Option<String> {
    let known = projects(app);
    let state = &app.pages.usage;
    if let Some(chosen) = &state.cost.project {
        if known.iter().any(|project| project.id == *chosen) {
            return Some(chosen.clone());
        }
    }
    let used = state.reports.as_ref().and_then(|reports| {
        reports
            .cost
            .range
            .projects
            .iter()
            .filter_map(|(id, amount)| id.clone().map(|id| (id, amount.usd)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    });
    used.map(|(id, _)| id)
        .or_else(|| known.first().map(|project| project.id.clone()))
}

/// Reads the releases of the shown project, off the window's thread.
pub(super) fn read_releases(app: &mut App) -> Task<Msg> {
    let Some(id) = release_project(app) else {
        app.pages.usage.cost.releases = Some(Ok(Vec::new()));
        return Task::none();
    };
    let known = projects(app);
    let Some((service, homes)) = service(app) else {
        return Task::none();
    };
    let state = &mut app.pages.usage.cost;
    state.project = Some(id.clone());
    state.request += 1;
    let request = state.request;
    let now = now_millis();
    crate::work::perform(
        async move { cost_page::project_releases(&service, &homes, &known, &id, now) },
        move |read| send(CostMsg::ReleasesRead(request, read)),
    )
}

pub(super) fn update(app: &mut App, message: CostMsg) -> Task<Msg> {
    let state = &mut app.pages.usage.cost;
    match message {
        CostMsg::Tab(tab) => {
            state.tab = tab;
            if tab == CostTab::Releases {
                return read_releases(app);
            }
        }
        CostMsg::Day(key) => state.day = Some(key),
        CostMsg::Session(at) => state.session = at,
        CostMsg::Project(id) => {
            state.project = Some(id);
            state.releases = None;
            state.release = 0;
            return read_releases(app);
        }
        CostMsg::ReleasesRead(request, read) => {
            if request == state.request {
                state.releases = Some(read);
            }
        }
        CostMsg::Release(at) => state.release = at,
        CostMsg::OpenRelease(folder) => return super::cost_links::open_release(app, &folder),
        CostMsg::ReleaseCost(folder, cost) => state.links.released(folder, cost),
        CostMsg::AwayCost(span, cost) => state.links.came_back(span, cost),
        CostMsg::WarnProject(on) => {
            if on && app.settings.tell_early.amount_usd.is_none() {
                return update(app, CostMsg::AskAmount);
            }
            state.due = None;
            change_settings(app, |s| s.tell_early.project_on = on);
        }
        CostMsg::WarnLimits(on) => {
            state.due = None;
            change_settings(app, |s| s.tell_early.limits_on = on);
        }
        CostMsg::AskAmount => {
            let set = app.settings.tell_early.amount_usd;
            state.typing = Some(set.map(|usd| format!("{usd}")).unwrap_or_default());
            return iced::widget::operation::focus(AMOUNT_ID);
        }
        CostMsg::Amount(typed) => state.typing = Some(typed),
        CostMsg::SaveAmount => {
            let Some(amount) = state.typing.as_deref().and_then(parse_amount) else {
                return Task::none();
            };
            state.typing = None;
            state.due = None;
            change_settings(app, |s| {
                s.tell_early.amount_usd = Some(amount);
                s.tell_early.project_on = true;
            });
        }
        CostMsg::Report(result, reply) => {
            crate::app::session_tools::answer(app, &reply, result);
        }
        CostMsg::Week(read) => {
            state.reading_week = false;
            match read {
                Ok(spent) => return tell_projects(app, &spent),
                Err(error) => app.status = error,
            }
        }
    }
    Task::none()
}

/// This week, from Monday's first millisecond to now.
fn week(now: i64) -> RangeWindow {
    let monday = monday_of(local_at(now).date_naive());
    let start = local_midnight(monday).unwrap_or(now);
    let keys = monday.iter_days().take(7).map(date_key).collect();
    RangeWindow {
        start,
        end: now,
        keys,
        hourly: false,
    }
}

fn week_spending(app: &mut App) -> Task<Msg> {
    if app.settings.tell_early.watched().is_none() || app.pages.usage.cost.reading_week {
        return Task::none();
    }
    let known: Vec<Project> = projects(app);
    let Some((service, homes)) = service(app) else {
        return Task::none();
    };
    app.pages.usage.cost.reading_week = true;
    let window = week(now_millis());
    crate::work::perform(
        async move {
            let files = service
                .lock()
                .map_err(|_| "Spending could not be read.".to_string())?
                .files(&homes, window.start);
            let cost = range_cost(&files, &known, &window);
            Ok(known
                .into_iter()
                .filter_map(|project| {
                    let used = cost.projects.get(&Some(project.id.clone()))?.usd;
                    Some((project.id, project.name, used))
                })
                .collect())
        },
        |read| send(CostMsg::Week(read)),
    )
}

/// One message for each project and week that passed the amount.
fn tell_projects(app: &mut App, spent: &[(String, String, f64)]) -> Task<Msg> {
    let Some(amount) = app.settings.tell_early.watched() else {
        return Task::none();
    };
    let monday = date_key(monday_of(local_at(now_millis()).date_naive()));
    let mut lines = Vec::new();
    for (id, name, used) in spent {
        let key = format!("{id}:{monday}");
        if *used <= amount || app.settings.tell_early.was_told(&key) {
            continue;
        }
        change_settings(app, |s| s.tell_early.set_told(key));
        lines.push(format!(
            "{name} has passed {} this week ({} at API prices).",
            format_usd(amount),
            format_usd(*used)
        ));
    }
    tell(app, lines)
}

/// One message for each limit window that runs out before it resets.
fn tell_limits(app: &mut App) -> Task<Msg> {
    if !app.settings.tell_early.limits_on {
        return Task::none();
    }
    let now = now_millis();
    let store = quota::snapshot(&app.missions.readings);
    let mut lines = Vec::new();
    for (provider, name) in [(quota::CLAUDE, "Claude"), (quota::CODEX, "Codex")] {
        let Some(entry) = store.get(provider) else {
            continue;
        };
        for window in &entry.windows {
            let Some(Outlook::RunsOut { at, .. }) =
                outlook(&window.key, window.percent, window.resets_at, now)
            else {
                continue;
            };
            let resets = window.resets_at.unwrap_or_default() / 3_600_000;
            let key = format!("{provider}:{}:{resets}", window.key);
            if app.settings.tell_early.was_told(&key) {
                continue;
            }
            change_settings(app, |s| s.tell_early.set_told(key));
            let span = if window.key == "seven_day" {
                "week"
            } else {
                "5 hours"
            };
            lines.push(format!(
                "The {name} limit for {span} runs out around {}, before it resets.",
                cost_page::day_and_time(at)
            ));
        }
    }
    tell(app, lines)
}

/// Records each line and shows it as a notification, off the window's thread.
fn tell(app: &mut App, lines: Vec<String>) -> Task<Msg> {
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    if lines.is_empty() {
        return Task::none();
    }
    let show = app.settings.notify_needs;
    let sound = app.settings.notification_sound;
    let now = now_millis();
    crate::work::perform(
        async move {
            for line in lines {
                crate::notify::append_history(&folder, |id| {
                    serde_json::json!({
                        "id": id, "message": line, "kind": "needs", "source": "needs",
                        "at": now, "read": false
                    })
                })?;
                if show {
                    let text = NotificationText {
                        title: "Usage".into(),
                        body: line.clone(),
                        attribution: "Dawsha".into(),
                    };
                    crate::notify_toast::show(&text, !sound, 0, None)?;
                }
            }
            Ok::<(), String>(())
        },
        Msg::Notified,
    )
}

/// Looks, every few minutes and only for what is on, whether there is something to tell.
pub(in crate::app) fn tell_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let away = super::cost_links::read_away(app);
    if app.pages.usage.cost.due.is_some_and(|due| now < due) {
        return away;
    }
    app.pages.usage.cost.due = Some(now + TELL_EVERY);
    let limits = tell_limits(app);
    Task::batch([away, limits, week_spending(app)])
}
