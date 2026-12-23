//! A project's own actions: its spending limit and the warnings for it, its worktree cleanup and
//! its settings (colour, initials, icon).

use super::{change_settings, App, Msg};
use crate::care::store::Limit;
use crate::delivery_ui::DeliveryMsg;
use crate::frame::project::{Project, INITIALS_KEY};
use dawsha_usage::service::UsageService;
use dawsha_usage::spend::{spend_period_key, SpendPeriod};
use iced::Task;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How often the spending of limited projects is read.
const SPEND_EVERY: Duration = Duration::from_secs(60);
const MAX_LIMIT_USD: f64 = 1_000_000.0;
/// The id of the amount field.
pub const AMOUNT_ID: &str = "care-amount";

/// The open project dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// The amount of a spending limit.
    Amount { project: String, text: String },
    /// Whether the amount counts per day or per week.
    Period { project: String, amount_usd: f64 },
    /// Name, icon and colour; `detected` is the picture the folder ships, once read.
    Settings {
        project: String,
        detected: Option<String>,
    },
    /// Asks before interrupting the working sessions of a project.
    /// Interrupting the working agents of one project, or of all with None.
    Pause { project: Option<String> },
}

/// What the project features hold while the window runs.
#[derive(Debug, Default)]
pub struct ProjectCare {
    pub dialog: Option<Dialog>,
    /// A spending warning being shown: the project and the sentence, and whether it is at 100%.
    pub notice: Option<(String, String, bool)>,
    due: Option<Instant>,
    reading: bool,
}

/// A project action.
#[derive(Debug, Clone)]
pub enum ProjectMsg {
    Spend(String),
    AmountText(String),
    AmountNext,
    PeriodPicked(bool),
    SpendRead(Result<BTreeMap<String, f64>, String>),
    DismissNotice,
    AskPause(String),
    AskPauseAll,
    Pause,
    Cleanup(String),
    /// Choose the commands that run after each reply.
    Checks(String),
    Settings(String),
    Colour(String, u32),
    Initials(String),
    ChooseIcon(String),
    DetectedIcon(String),
    DetectedRead(String, Option<String>),
    IconRead(String, Option<String>),
}

fn name_of(app: &App, id: &str) -> String {
    super::sidebar_actions::find(app, id).map_or_else(|| "This project".into(), |p| p.name)
}

/// A dollar amount typed in the limit dialog, or None when it is not a usable positive amount.
pub fn parse_amount(text: &str) -> Option<f64> {
    let digits = text.trim();
    let digits = digits.strip_prefix('$').unwrap_or(digits);
    let (whole, cents) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !plain(whole) || !plain(cents) || cents.len() > 2 {
        return None;
    }
    let value: f64 = digits.parse().ok()?;
    (value > 0.0 && value <= MAX_LIMIT_USD).then_some(value)
}

/// "$20" or "$12.50".
pub fn dollars(amount: f64) -> String {
    if amount.fract() == 0.0 {
        format!("${amount:.0}")
    } else {
        format!("${amount:.2}")
    }
}

fn message(name: &str, percent: u64, spent: f64, limit: Limit) -> String {
    let period = if limit.weekly { "weekly" } else { "daily" };
    let words = format!("{} {period} limit", dollars(limit.amount_usd));
    if percent == 100 {
        format!("{name} has reached its {words} ({} used).", dollars(spent))
    } else {
        format!("{name} has used {} of its {words}.", dollars(spent))
    }
}

/// Reads the spending of the limited projects when due, off the window's thread.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let care = &app.sidebar.project_care;
    if care.reading || care.due.is_some_and(|due| now < due) {
        return Task::none();
    }
    app.sidebar.project_care.due = Some(now + SPEND_EVERY);
    let limits = app.settings.care.limits();
    let Some(usage) = app.locations.usage.clone().filter(|_| !limits.is_empty()) else {
        return Task::none();
    };
    let projects: Vec<dawsha_usage::agent::Project> = super::sidebar::projects(app)
        .into_iter()
        .map(|p| dawsha_usage::agent::Project {
            id: p.id,
            name: p.name,
            folder: p.folder,
        })
        .collect();
    app.sidebar.project_care.reading = true;
    let limits: BTreeMap<_, _> = limits
        .into_iter()
        .map(|(id, limit)| {
            let period = if limit.weekly {
                SpendPeriod::Week
            } else {
                SpendPeriod::Day
            };
            let amount_usd = limit.amount_usd;
            (id, dawsha_usage::spend::SpendLimit { amount_usd, period })
        })
        .collect();
    let at = super::care::now_millis();
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let mut service = UsageService::new(usage.history.clone());
                service.load();
                service.snapshot(&usage.homes, at, &projects, &limits).spend
            })
            .await
            .map_err(|_| "Spending could not be read.".to_string())
        },
        |read| {
            Msg::Sidebar(super::sidebar::SidebarMsg::Project(ProjectMsg::SpendRead(
                read,
            )))
        },
    )
}

/// Warns once per period at 80% and again at 100%.
fn spent(app: &mut App, totals: &BTreeMap<String, f64>) {
    let now = super::care::now_millis();
    for (id, limit) in app.settings.care.limits() {
        let spent = totals.get(&id).copied().unwrap_or(0.0);
        let period = if limit.weekly {
            SpendPeriod::Week
        } else {
            SpendPeriod::Day
        };
        let key = format!("{id}:{}", spend_period_key(now, period));
        for percent in [80_u64, 100] {
            let line = limit.amount_usd * if percent == 80 { 0.8 } else { 1.0 };
            if spent < line || app.settings.care.warned(&key, percent) {
                continue;
            }
            let words = message(&name_of(app, &id), percent, spent, limit);
            app.sidebar.project_care.notice = Some((id.clone(), words, percent == 100));
            change_settings(app, |s| s.care.set_warned(&key, percent));
        }
    }
}

fn set_limit(app: &mut App, project: &str, limit: Option<Limit>) {
    change_settings(app, |s| s.care.set_limit(project, limit));
    app.sidebar.project_care.due = None;
}

/// The sessions, of one project or of all, whose agent is busy now. One showing a permission question
/// gets no key: an Esc there would answer it.
pub fn working(app: &App, project: Option<&str>) -> Vec<u64> {
    super::sidebar::sessions(app)
        .into_iter()
        .filter(|s| project.is_none_or(|id| s.project == id))
        .filter(|s| s.state == crate::frame::model::State::Working)
        .filter(|s| {
            app.panes.get(s.pane).is_some_and(|pane| {
                pane.kind != crate::pane::Kind::Shell
                    && crate::mini::permission_prompt(pane).is_none()
            })
        })
        .map(|s| s.id)
        .collect()
}

fn pause(app: &mut App) {
    let Some(Dialog::Pause { project }) = app.sidebar.project_care.dialog.take() else {
        return;
    };
    let sessions = working(app, project.as_deref());
    for session in &sessions {
        app.send(dawsha_core::message::Message::Input {
            session: dawsha_core::ids::SessionId(*session),
            bytes: vec![0x1b],
        });
    }
    let noun = if sessions.len() == 1 {
        "session"
    } else {
        "sessions"
    };
    app.status = format!("Interrupted {} {noun}.", sessions.len());
}

/// The folder of a project's recent entry, which the icon actions are keyed by.
fn icon_folder(app: &App, id: &str) -> Option<String> {
    let project = super::sidebar_actions::find(app, id)?;
    app.settings
        .recent_folders
        .iter()
        .find(|recent| crate::recent::same(recent, &project.folder))
        .cloned()
}

fn set_initials(project: &mut Project, on: bool) {
    if on {
        project.extra.insert(INITIALS_KEY.into(), Value::Bool(true));
    } else {
        project.extra.remove(INITIALS_KEY);
    }
}

fn settings_dialog(app: &mut App, id: String) -> Task<Msg> {
    let Some(project) = super::sidebar_actions::find(app, &id) else {
        return Task::none();
    };
    app.sidebar.project_care.dialog = Some(Dialog::Settings {
        project: id.clone(),
        detected: None,
    });
    let folder = project.folder;
    crate::work::perform(
        async move {
            crate::project_icons::detected_icon_label(&folder)
                .ok()
                .flatten()
        },
        move |found| {
            Msg::Sidebar(super::sidebar::SidebarMsg::Project(
                ProjectMsg::DetectedRead(id.clone(), found),
            ))
        },
    )
}

/// Applies one project action.
pub(super) fn update(app: &mut App, msg: ProjectMsg) -> Task<Msg> {
    match msg {
        ProjectMsg::Spend(project) => {
            let text = app
                .settings
                .care
                .limit(&project)
                .map(|l| dollars(l.amount_usd).trim_start_matches('$').to_string())
                .unwrap_or_default();
            app.sidebar.project_care.dialog = Some(Dialog::Amount { project, text });
            return iced::widget::operation::focus(AMOUNT_ID);
        }
        ProjectMsg::AmountText(typed) => {
            if let Some(Dialog::Amount { text, .. }) = app.sidebar.project_care.dialog.as_mut() {
                *text = typed;
            }
        }
        ProjectMsg::AmountNext => {
            let Some(Dialog::Amount { project, text }) = app.sidebar.project_care.dialog.clone()
            else {
                return Task::none();
            };
            if text.trim().is_empty() {
                app.sidebar.project_care.dialog = None;
                if app.settings.care.limit(&project).is_some() {
                    set_limit(app, &project, None);
                }
            } else if let Some(amount_usd) = parse_amount(&text) {
                app.sidebar.project_care.dialog = Some(Dialog::Period {
                    project,
                    amount_usd,
                });
            }
        }
        ProjectMsg::PeriodPicked(weekly) => {
            if let Some(Dialog::Period {
                project,
                amount_usd,
            }) = app.sidebar.project_care.dialog.take()
            {
                set_limit(app, &project, Some(Limit { amount_usd, weekly }));
            }
        }
        ProjectMsg::SpendRead(read) => {
            app.sidebar.project_care.reading = false;
            match read {
                Ok(totals) => spent(app, &totals),
                Err(error) => app.status = error,
            }
        }
        ProjectMsg::DismissNotice => app.sidebar.project_care.notice = None,
        ProjectMsg::AskPause(project) => {
            app.sidebar.project_care.notice = None;
            if working(app, Some(&project)).is_empty() {
                app.status = format!("No agents are working in {}.", name_of(app, &project));
            } else {
                app.sidebar.project_care.dialog = Some(Dialog::Pause {
                    project: Some(project),
                });
            }
        }
        ProjectMsg::AskPauseAll => {
            if working(app, None).is_empty() {
                app.status = "No agents are working.".into();
            } else {
                app.sidebar.project_care.dialog = Some(Dialog::Pause { project: None });
            }
        }
        ProjectMsg::Pause => pause(app),
        ProjectMsg::Cleanup(id) => {
            if let Some(opened) = super::sidebar_actions::use_project(app, &id) {
                let listed = super::update(app, Msg::Delivery(DeliveryMsg::OpenCleanup));
                return Task::batch([opened, listed]);
            }
        }
        ProjectMsg::Checks(id) => {
            return super::update(app, Msg::Turn(super::turns::TurnMsg::ChecksPick(id)))
        }
        ProjectMsg::Settings(id) => return settings_dialog(app, id),
        ProjectMsg::DetectedRead(id, found) => {
            if let Some(Dialog::Settings { project, detected }) =
                app.sidebar.project_care.dialog.as_mut()
            {
                if *project == id {
                    *detected = found;
                }
            }
        }
        ProjectMsg::Colour(id, color) => {
            super::sidebar_actions::change_project(app, &id, |p| {
                p.color = Some(format!("#{color:06x}"));
            });
        }
        ProjectMsg::Initials(id) => {
            super::sidebar_actions::change_project(app, &id, |p| set_initials(p, true));
            if let Some(folder) = icon_folder(app, &id) {
                change_settings(app, |s| {
                    s.project_icons.remove(&folder);
                });
            }
        }
        ProjectMsg::ChooseIcon(id) => {
            if let Some(folder) = icon_folder(app, &id) {
                return super::home::pick_project_icon(app, folder);
            }
        }
        ProjectMsg::DetectedIcon(id) => {
            super::sidebar_actions::change_project(app, &id, |p| set_initials(p, false));
            if let Some(folder) = icon_folder(app, &id) {
                super::home::use_detected_project_icon(app, &folder);
                return crate::work::perform(
                    async move {
                        let path = crate::project_icons::resolved_icon_path(&folder, None);
                        (folder, path)
                    },
                    |(folder, path)| {
                        Msg::Sidebar(super::sidebar::SidebarMsg::Project(ProjectMsg::IconRead(
                            folder, path,
                        )))
                    },
                );
            }
        }
        ProjectMsg::IconRead(folder, path) => {
            // A picture chosen since wins over this older read.
            if !app.settings.project_icons.contains_key(&folder) {
                app.home.icon_paths.insert(folder, path);
            }
        }
    }
    Task::none()
}

/// A picture was chosen for `folder`: it shows at once, instead of any initials.
pub(super) fn icon_chosen(app: &mut App, folder: &str, path: &str) {
    app.home
        .icon_paths
        .insert(folder.to_string(), Some(path.to_string()));
    let ids: Vec<String> = app
        .settings
        .sidebar
        .projects
        .iter()
        .filter(|p| p.initials() && crate::recent::same(&p.folder, folder))
        .map(|p| p.id.clone())
        .collect();
    for id in ids {
        super::sidebar_actions::change_project(app, &id, |p| set_initials(p, false));
    }
}
