//! The Settings rows with their own switches and typed values: what a new session opens as, the In this chat tab's
//! looks, the recap, typed paths and the recording limits.

use super::settings_screen::SettingsMsg;
use super::{App, Msg};
use crate::settings_more::{agy_path, jar_path, Limits, DRAWER_MAX, DRAWER_MIN};
use dawsha_models::{ask, local_address, Addresses, Reply, Server};
use dawsha_recordings::limits::{self, Plan, KEEP_DAYS_RANGE, MEGABYTES_RANGE};
use iced::Task;
use std::collections::{HashMap, HashSet};

/// A value the person types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Typed {
    AgyPath,
    JarPath,
    LmStudioAddress,
    OllamaAddress,
    DrawerHeight,
    KeepDays,
    MaxSize,
}

impl Typed {
    /// The id of the field, to put the cursor in it.
    pub fn id(self) -> &'static str {
        match self {
            Typed::AgyPath => "settings-agy-path",
            Typed::JarPath => "settings-plantuml-jar",
            Typed::LmStudioAddress => "settings-lm-studio-address",
            Typed::OllamaAddress => "settings-ollama-address",
            Typed::DrawerHeight => "settings-drawer-height",
            Typed::KeepDays => "settings-keep-days",
            Typed::MaxSize => "settings-max-size",
        }
    }
}

/// What is half typed in the fields, and a recording limit waiting for its answer.
#[derive(Debug, Default, Clone)]
pub struct TypedRows {
    pub drafts: HashMap<Typed, String>,
    pub errors: HashMap<Typed, &'static str>,
    /// New limits that would delete recordings now, with what they would delete.
    pub ask: Option<(Limits, Plan)>,
    /// The setup guide while it is open, with the starter prompt picked in it.
    pub guide: Option<Option<usize>>,
}

/// What the local model servers last said, in the words Settings shows.
#[derive(Debug, Default, Clone)]
pub struct LocalModels {
    pub lm_studio: Option<String>,
    pub ollama: Option<String>,
    pub checking: bool,
}

/// The prompts the setup guide offers to type, as released.
pub const STARTERS: [(&str, &str); 3] = [
    (
        "Explain this codebase",
        "Explain this codebase: what it does, how it is laid out and where to start reading.",
    ),
    (
        "Find and fix a failing test",
        "Run the tests, find a failing one and fix it.",
    ),
    ("Write a README", "Write a clear README for this project."),
];

#[derive(Debug, Clone)]
pub enum MoreMsg {
    /// Opens (with the starter picked) or closes the setup guide.
    Guide(Option<Option<usize>>),
    /// Starts the first session with this launcher from the setup guide.
    StartFirst(usize),
    ShowAllPorts(bool),
    RelayInMenu(bool),
    Recap(bool),
    CarryOn(bool),
    KeepAwake(bool),
    LiveMotion(bool),
    ReduceMotion(crate::settings_more::ReduceMotion),
    CompactRows(bool),
    OpenAs(crate::pane::Kind, bool),
    Focus(Typed),
    Input(Typed, String),
    Submit(Typed),
    /// Empty a typed path.
    Clear(Typed),
    /// Pick the PlantUML jar in the system's file dialog.
    BrowseJar,
    JarPicked(Option<String>),
    Planned(Limits, Plan),
    ConfirmLimit,
    CancelLimit,
    Cleaned(usize),
    CheckLocal,
    LocalChecked(Addresses, String, String),
}

fn save(app: &mut App, change: impl FnOnce(&mut crate::settings_more::More)) {
    super::change_settings(app, |settings| change(&mut settings.more));
}

pub(super) fn update(app: &mut App, message: MoreMsg) -> Task<Msg> {
    match message {
        MoreMsg::Recap(on) => {
            save(app, |more| more.show_recap = on);
            super::quiet::sync(app);
        }
        MoreMsg::CarryOn(on) => {
            save(app, |more| more.carry_on_after_limit = on);
            if !on {
                app.carry_on.limits.clear();
                super::quiet::sync(app);
            }
        }
        MoreMsg::KeepAwake(on) => save(app, |more| more.keep_awake = on),
        MoreMsg::LiveMotion(on) => {
            save(app, |more| more.live_activity_motion = on);
            super::in_chat::sync_looks(app);
        }
        MoreMsg::ReduceMotion(choice) => {
            save(app, |more| more.reduce_motion = choice);
        }
        MoreMsg::CompactRows(on) => {
            save(app, |more| more.compact_inventory = on);
            super::in_chat::sync_looks(app);
        }
        MoreMsg::Guide(open) => {
            app.settings_screen.typed.guide = open;
            if open.is_none() {
                super::start_flow::guide_closed(app);
            } else {
                return super::start_flow::check_agents(app);
            }
        }
        MoreMsg::RelayInMenu(on) => save(app, |more| more.relay_in_menu = on),
        MoreMsg::StartFirst(launcher) => {
            let starter = app.settings_screen.typed.guide.take().flatten();
            super::start_flow::guide_closed(app);
            super::background::close_settings(app);
            let cwd = app.settings.folder.clone().unwrap_or_default();
            match starter.and_then(|at| STARTERS.get(at)) {
                Some((_, text)) => {
                    super::worktree_flow::start_unsent_in(app, launcher, (*text).to_string(), cwd)
                }
                None => {
                    super::launch::spawn_launcher(app, launcher, Vec::new(), cwd);
                }
            }
        }
        MoreMsg::ShowAllPorts(on) => {
            super::prefs::change_settings(app, |settings| settings.show_all_ports = on)
        }
        MoreMsg::OpenAs(kind, chat) => save(app, |more| more.chat_views.set(kind, chat)),
        MoreMsg::Focus(field) => return iced::widget::operation::focus(field.id()),
        MoreMsg::Input(field, text) => input(app, field, text),
        MoreMsg::Submit(field) => return submit(app, field),
        MoreMsg::Clear(field) => {
            input(app, field, String::new());
            app.settings_screen.typed.drafts.remove(&field);
        }
        MoreMsg::BrowseJar => return pick_jar(),
        MoreMsg::JarPicked(path) => {
            if let Some(path) = path {
                input(app, Typed::JarPath, path);
                return submit(app, Typed::JarPath);
            }
        }
        MoreMsg::Planned(limits, plan) => {
            if plan.ids.is_empty() {
                apply_limits(app, limits);
            } else {
                app.settings_screen.typed.ask = Some((limits, plan));
            }
        }
        MoreMsg::ConfirmLimit => {
            if let Some((limits, _)) = app.settings_screen.typed.ask.take() {
                apply_limits(app, limits);
                if app.settings.more.recording_limits != limits {
                    return Task::none();
                }
                let live = live_recordings(app);
                return crate::work::perform(
                    async move {
                        let root = dawsha_recordings::paths::recordings_dir();
                        limits::clean(&root, now(), limits, &live).len()
                    },
                    |count| Msg::SettingsScreen(SettingsMsg::More(MoreMsg::Cleaned(count))),
                );
            }
        }
        MoreMsg::CancelLimit => {
            app.settings_screen.typed.ask = None;
            app.settings_screen.typed.drafts.remove(&Typed::KeepDays);
            app.settings_screen.typed.drafts.remove(&Typed::MaxSize);
        }
        MoreMsg::CheckLocal => return check_local(app),
        MoreMsg::LocalChecked(asked, lm_studio, ollama) => {
            app.settings_screen.local_models = LocalModels {
                lm_studio: Some(lm_studio),
                ollama: Some(ollama),
                checking: false,
            };
            // An address changed while the old one was being asked.
            if asked != crate::model_search::addresses(&app.settings.more) {
                return check_local(app);
            }
        }
        MoreMsg::Cleaned(count) => {
            let noun = if count == 1 {
                "recording"
            } else {
                "recordings"
            };
            app.status = format!("Deleted {count} {noun}.");
            return super::recordings::read_recordings(app);
        }
    }
    Task::none()
}

fn pick_jar() -> Task<Msg> {
    crate::work::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title("Choose the PlantUML jar")
                .add_filter("Java archive", &["jar"])
                .pick_file()
                .await
                .map(|file| file.path().display().to_string())
        },
        |path| Msg::SettingsScreen(SettingsMsg::More(MoreMsg::JarPicked(path))),
    )
}

fn input(app: &mut App, field: Typed, text: String) {
    let rows = &mut app.settings_screen.typed;
    rows.drafts.insert(field, text.clone());
    rows.errors.remove(&field);
    match field {
        Typed::AgyPath => match agy_path(&text) {
            Ok(path) => save(app, |more| more.agy_path = path),
            Err(why) => {
                rows.errors.insert(field, why);
            }
        },
        Typed::JarPath => match jar_path(&text) {
            Ok(path) => save(app, |more| more.plantuml_jar_path = path),
            Err(why) => {
                rows.errors.insert(field, why);
            }
        },
        Typed::DrawerHeight => {
            if let Ok(height) = text.trim().parse::<u16>() {
                if (DRAWER_MIN..=DRAWER_MAX).contains(&height) {
                    save(app, |more| more.shell_drawer_height = height);
                }
            }
        }
        Typed::LmStudioAddress => match local_address(&text) {
            Ok(address) => save(app, |more| more.lm_studio_address = address),
            Err(why) => {
                rows.errors.insert(field, why);
            }
        },
        Typed::OllamaAddress => match local_address(&text) {
            Ok(address) => save(app, |more| more.ollama_address = address),
            Err(why) => {
                rows.errors.insert(field, why);
            }
        },
        // A limit can delete recordings, so it waits for Enter.
        Typed::KeepDays | Typed::MaxSize => {}
    }
}

fn submit(app: &mut App, field: Typed) -> Task<Msg> {
    let Some(text) = app.settings_screen.typed.drafts.get(&field).cloned() else {
        return Task::none();
    };
    let (range, wrong) = match field {
        Typed::KeepDays => (KEEP_DAYS_RANGE, "Enter a number of days from 1 to 365."),
        Typed::MaxSize => (MEGABYTES_RANGE, "Enter a number of MB from 50 to 51200."),
        _ => {
            // The value is saved as it is typed; Enter shows what was kept.
            if !app.settings_screen.typed.errors.contains_key(&field) {
                app.settings_screen.typed.drafts.remove(&field);
            }
            return match field {
                Typed::LmStudioAddress | Typed::OllamaAddress => check_local(app),
                _ => Task::none(),
            };
        }
    };
    if text.trim().is_empty() {
        app.settings_screen.typed.drafts.remove(&field);
        return Task::none();
    }
    let Some(value) = text
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|v| (range.0..=range.1).contains(v))
    else {
        app.settings_screen.typed.errors.insert(field, wrong);
        return Task::none();
    };
    let mut next = app.settings.more.recording_limits;
    if field == Typed::KeepDays {
        next.keep_days = Some(value);
    } else {
        next.max_megabytes = Some(value);
    }
    let live = live_recordings(app);
    crate::work::perform(
        async move {
            let root = dawsha_recordings::paths::recordings_dir();
            limits::plan(&root, now(), next, &live)
        },
        move |plan| Msg::SettingsScreen(SettingsMsg::More(MoreMsg::Planned(next, plan))),
    )
}

fn found(reply: Reply) -> String {
    match reply {
        Reply::Running(models) if models.len() == 1 => "1 model".into(),
        Reply::Running(models) => format!("{} models", models.len()),
        Reply::NotRunning => "Not running".into(),
        Reply::Failed(why) => why,
    }
}

/// Asks both local servers what they hold, away from the window's thread.
pub(super) fn check_local(app: &mut App) -> Task<Msg> {
    if app.settings_screen.local_models.checking {
        return Task::none();
    }
    app.settings_screen.local_models.checking = true;
    let asked = crate::model_search::addresses(&app.settings.more);
    crate::work::perform(
        async move {
            let lm_studio = found(ask(Server::LmStudio, &asked.lm_studio));
            let ollama = found(ask(Server::Ollama, &asked.ollama));
            (asked, lm_studio, ollama)
        },
        |(asked, lm_studio, ollama)| {
            let checked = MoreMsg::LocalChecked(asked, lm_studio, ollama);
            Msg::SettingsScreen(SettingsMsg::More(checked))
        },
    )
}

fn apply_limits(app: &mut App, limits: Limits) {
    save(app, |more| more.recording_limits = limits);
    app.settings_screen.typed.drafts.remove(&Typed::KeepDays);
    app.settings_screen.typed.drafts.remove(&Typed::MaxSize);
}

fn live_recordings(app: &App) -> HashSet<String> {
    app.panel
        .recordings
        .entries
        .iter()
        .flatten()
        .filter(|entry| entry.live)
        .map(|entry| entry.id.clone())
        .collect()
}

fn now() -> i64 {
    crate::services_ui::now_millis()
}
