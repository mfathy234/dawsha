//! This module provides functionality for parsing and serializing application settings.

use dawsha_services::run_commands::{sanitize_run_overrides, RunOverride};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Represents one of the visual themes offered by the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    GridDark,
    DawshaCards,
    GraphiteCards,
    DawshaDaylight,
    DawshaDaylightDark,
    Midnight,
    Graphite,
    Paper,
    Nord,
    CatppuccinMocha,
    GithubLight,
}

impl Theme {
    /// Every theme in the appearance picker, in display order.
    pub const ALL: [Self; 11] = [
        Self::GridDark,
        Self::DawshaCards,
        Self::GraphiteCards,
        Self::DawshaDaylight,
        Self::DawshaDaylightDark,
        Self::Midnight,
        Self::Graphite,
        Self::Paper,
        Self::Nord,
        Self::CatppuccinMocha,
        Self::GithubLight,
    ];

    /// The stable identifier saved in settings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::GridDark => "grid-dark",
            Self::DawshaCards => "dawsha-cards",
            Self::GraphiteCards => "graphite-cards",
            Self::DawshaDaylight => "dawsha-daylight",
            Self::DawshaDaylightDark => "dawsha-daylight-dark",
            Self::Midnight => "midnight",
            Self::Graphite => "graphite",
            Self::Paper => "paper",
            Self::Nord => "nord",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::GithubLight => "github-light",
        }
    }

    /// The display name used by Electron's appearance picker.
    pub const fn name(self) -> &'static str {
        match self {
            Self::GridDark => "Dawsha",
            Self::DawshaCards => "Dawsha Cards",
            Self::GraphiteCards => "Graphite Cards",
            Self::DawshaDaylight => "Dawsha Daylight",
            Self::DawshaDaylightDark => "Dawsha Daylight, dark terminal",
            Self::Midnight => "Midnight",
            Self::Graphite => "Graphite",
            Self::Paper => "Paper",
            Self::Nord => "Nord",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::GithubLight => "GitHub Light",
        }
    }

    /// Whether the app surfaces use a light palette.
    pub const fn is_light(self) -> bool {
        matches!(
            self,
            Self::DawshaDaylight | Self::DawshaDaylightDark | Self::Paper | Self::GithubLight
        )
    }

    /// Resolves current IDs and migrates settings from the former two-theme picker.
    pub fn from_id(value: &str) -> Option<Self> {
        Some(match value {
            "grid-dark" | "Dark" | "dark" => Self::GridDark,
            "dawsha-cards" => Self::DawshaCards,
            "graphite-cards" => Self::GraphiteCards,
            "dawsha-daylight" | "Light" | "light" => Self::DawshaDaylight,
            "dawsha-daylight-dark" => Self::DawshaDaylightDark,
            "midnight" => Self::Midnight,
            "graphite" => Self::Graphite,
            "paper" => Self::Paper,
            "nord" => Self::Nord,
            "catppuccin-mocha" => Self::CatppuccinMocha,
            "github-light" => Self::GithubLight,
            _ => return None,
        })
    }

    /// Compatibility alias for code written before the full theme picker.
    #[allow(non_upper_case_globals)]
    pub const Dark: Self = Self::GridDark;
    /// Compatibility alias for code written before the full theme picker.
    #[allow(non_upper_case_globals)]
    pub const Light: Self = Self::DawshaDaylight;
}

/// The optional accent applied over a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    /// Uses the accent shipped with the selected theme.
    #[default]
    Emerald,
    /// Applies the Ember orange accent.
    Ember,
}

impl Accent {
    /// The stable identifier saved in settings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Emerald => "",
            Self::Ember => "ember",
        }
    }

    /// Resolves a saved accent ID, defaulting to the theme's own accent.
    pub fn from_id(value: &str) -> Self {
        if value == "ember" {
            Self::Ember
        } else {
            Self::Emerald
        }
    }
}

/// Application configuration settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub shell: Option<String>,
    pub font_size: f32,
    /// Optional family name for interface text; `None` uses Geist.
    pub ui_font: Option<String>,
    /// Optional family name for code and terminal text; `None` uses JetBrains Mono.
    pub code_font: Option<String>,
    /// Optional family name for Arabic text; `None` uses Dawsha Arabic.
    pub arabic_font: Option<String>,
    pub theme: Theme,
    /// Optional accent override applied to the selected theme.
    pub accent: Accent,
    pub confirm_close: bool,
    /// The folder new sessions start in; None is the supervisor's own folder.
    pub folder: Option<String>,
    /// Folders used before, most recent first (at most [`RECENT_CAP`]).
    pub recent_folders: Vec<String>,
    /// Whether a session that needs the user shows a Windows notification.
    pub notify_needs: bool,
    /// Whether Windows notifications play the system sound (Electron's `sessionInfo.sound`).
    pub notification_sound: bool,
    /// Whether long completed shell commands show a Windows notification.
    pub notify_long_commands: bool,
    /// Whether returning after a long absence shows waiting and finished agent sessions.
    pub catch_up: bool,
    /// Whether Windows startup launches the main window hidden with the tray icon available.
    pub start_hidden: bool,
    /// Whether text copied inside Dawsha is kept in the clipboard history (Electron's `clipboardHistory`).
    pub clipboard_history: bool,
    /// Whether sessions started from now on are recorded by the supervisor.
    pub record_sessions: bool,
    /// Whether Pip, the companion, is shown in the main window and the Mini window.
    pub companion: bool,
    /// Where the Mini window was last left, in window pixels; None uses the default place.
    pub mini_bounds: Option<MiniBounds>,
    /// Whether the Mini list is folded under its header.
    pub mini_folded: bool,
    /// Whether Mini rows show only one line.
    pub mini_compact: bool,
    /// Whether idle and ended sessions are shown in Mini.
    pub mini_idle_open: bool,
    /// The setup command run in a new worktree of each folder, keyed by folder (Electron's per-project `worktreeSetup`).
    pub worktree_setup: BTreeMap<String, String>,
    /// Folders whose merge-when-green the person already agreed to, so it is asked once per folder.
    pub merge_confirmed: BTreeSet<String>,
    /// Folders whose GitHub pull requests should tidy their session/worktree after merge or close.
    pub tidy_up: BTreeSet<String>,
    /// The merge command of a project, when it is not the default.
    pub merge_commands: BTreeMap<String, String>,
    /// Why a saved session was closed by a tidy-up, by agent session id.
    pub tidy_notes: BTreeMap<String, String>,
    /// The local run commands the user saved for each checkout, kept under `runCommands` as Electron keeps them.
    pub run_commands: Vec<RunOverride>,
    /// Provider projects hidden on the Team Board.
    pub devops_hidden_project_ids: Vec<String>,
    /// Minutes between private provider refreshes.
    pub devops_refresh_minutes: u64,
    /// Git starting points keyed by supervisor session id, saved with the session workspace.
    pub session_baselines: BTreeMap<String, serde_json::Value>,
}

/// A window's place and size in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// How many recent folders are kept.
pub const RECENT_CAP: usize = 8;

impl Default for Settings {
    fn default() -> Self {
        Self {
            shell: None,
            font_size: 14.0,
            ui_font: None,
            code_font: None,
            arabic_font: None,
            theme: Theme::GridDark,
            accent: Accent::Emerald,
            confirm_close: true,
            folder: None,
            recent_folders: Vec::new(),
            notify_needs: true,
            notification_sound: false,
            notify_long_commands: true,
            catch_up: false,
            start_hidden: false,
            clipboard_history: true,
            record_sessions: false,
            companion: true,
            mini_bounds: None,
            mini_folded: false,
            mini_compact: false,
            mini_idle_open: false,
            worktree_setup: BTreeMap::new(),
            merge_confirmed: BTreeSet::new(),
            tidy_up: BTreeSet::new(),
            merge_commands: BTreeMap::new(),
            tidy_notes: BTreeMap::new(),
            run_commands: Vec::new(),
            devops_hidden_project_ids: Vec::new(),
            devops_refresh_minutes: 5,
            session_baselines: BTreeMap::new(),
        }
    }
}

/// How long a worktree setup command may be, in characters (the same limit as Electron's editor).
pub const SETUP_COMMAND_MAX: usize = 8000;

/// Saves the current folder's setup command, trimming it and removing the entry when it is blank.
pub fn save_setup_command(
    settings: &mut Settings,
    folder: &str,
    command: &str,
) -> Result<(), String> {
    let trimmed = command.trim();
    if trimmed.chars().count() > SETUP_COMMAND_MAX {
        return Err("Setup command must be 8,000 characters or fewer.".into());
    }
    if trimmed.is_empty() {
        settings.worktree_setup.remove(folder);
    } else {
        settings
            .worktree_setup
            .insert(folder.to_string(), trimmed.to_string());
    }
    Ok(())
}

/// Parses a JSON string into a `Settings` struct, collecting warnings for invalid values.
pub fn parse(text: &str) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut warnings = Vec::new();

    if text.trim().is_empty() {
        return (settings, warnings);
    }

    let val = match serde_json::from_str::<Value>(text) {
        Ok(v) => v,
        Err(_) => {
            return (
                Settings::default(),
                vec!["Invalid JSON structure".to_string()],
            );
        }
    };

    let obj = match val.as_object() {
        Some(o) => o,
        None => {
            return (
                Settings::default(),
                vec!["JSON must be an object".to_string()],
            );
        }
    };

    if let Some(v) = obj.get("shell") {
        match v {
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    settings.shell = Some(trimmed.to_string());
                } else {
                    settings.shell = None;
                    warnings.push("Shell must be a non-empty string".into());
                }
            }
            Value::Null => {
                settings.shell = None;
            }
            _ => {
                settings.shell = None;
                warnings.push("Shell must be a non-empty string".into());
            }
        }
    }

    if let Some(v) = obj.get("fontSize") {
        match v.as_f64() {
            Some(f) => {
                let clamped = f.clamp(8.0, 32.0);
                if clamped != f {
                    warnings.push("fontSize was out of range and was clamped".into());
                }
                settings.font_size = clamped as f32;
            }
            None => {
                warnings.push("fontSize must be a number".into());
                // settings.font_size remains default 14.0
            }
        }
    }

    settings.ui_font = optional_font(obj.get("uiFont"));
    settings.code_font = optional_font(obj.get("codeFont"));
    settings.arabic_font = optional_font(obj.get("arabicFont"));

    if let Some(v) = obj.get("theme") {
        match v.as_str() {
            Some(s) => match Theme::from_id(s) {
                Some(theme) => settings.theme = theme,
                None => {
                    settings.theme = Theme::GridDark;
                    warnings.push("Invalid theme value".into());
                }
            },
            None => {
                settings.theme = Theme::Dark;
                warnings.push("Theme must be a string".into());
            }
        }
    }

    if let Some(v) = obj.get("accent") {
        match v.as_str() {
            Some(value) => settings.accent = Accent::from_id(value),
            None => warnings.push("Accent must be a string".into()),
        }
    }

    if let Some(v) = obj.get("confirmClose") {
        match v.as_bool() {
            Some(b) => settings.confirm_close = b,
            None => {
                settings.confirm_close = true;
                warnings.push("confirmClose must be a boolean".into());
            }
        }
    }

    if let Some(v) = obj.get("folder") {
        match v {
            Value::Null => settings.folder = None,
            Value::String(s) => settings.folder = crate::recent::clean(s),
            _ => warnings.push("folder must be a string".into()),
        }
    }

    if let Some(v) = obj.get("notifyNeeds") {
        match v.as_bool() {
            Some(b) => settings.notify_needs = b,
            None => warnings.push("notifyNeeds must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("notificationSound") {
        match v.as_bool() {
            Some(b) => settings.notification_sound = b,
            None => warnings.push("notificationSound must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("notifyLongCommands") {
        match v.as_bool() {
            Some(enabled) => settings.notify_long_commands = enabled,
            None => warnings.push("notifyLongCommands must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("catchUp") {
        match v.as_bool() {
            Some(b) => settings.catch_up = b,
            None => warnings.push("catchUp must be a boolean".into()),
        }
    }
    if let Some(v) = obj.get("startHidden") {
        match v.as_bool() {
            Some(b) => settings.start_hidden = b,
            None => warnings.push("startHidden must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("clipboardHistory") {
        match v.as_bool() {
            Some(b) => settings.clipboard_history = b,
            None => warnings.push("clipboardHistory must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("recordSessions") {
        match v.as_bool() {
            Some(b) => settings.record_sessions = b,
            None => warnings.push("recordSessions must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("recentFolders") {
        match v.as_array() {
            Some(items) => {
                let names: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
                if names.len() != items.len() {
                    warnings.push("recentFolders must only hold strings".into());
                }
                // Oldest first, so the first entry ends up most recent.
                settings.recent_folders = names.iter().rev().fold(Vec::new(), |list, name| {
                    crate::recent::push(&list, name, RECENT_CAP)
                });
            }
            None => warnings.push("recentFolders must be a list".into()),
        }
    }

    if let Some(v) = obj.get("companionEnabled") {
        match v.as_bool() {
            Some(b) => settings.companion = b,
            None => warnings.push("companionEnabled must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("miniBounds") {
        match v {
            Value::Null => settings.mini_bounds = None,
            _ => match parse_bounds(v) {
                Some(bounds) => settings.mini_bounds = Some(bounds),
                None => warnings.push("miniBounds must hold x, y, width and height numbers".into()),
            },
        }
    }

    for (key, target) in [
        ("miniFolded", &mut settings.mini_folded),
        ("miniCompact", &mut settings.mini_compact),
        ("miniIdleOpen", &mut settings.mini_idle_open),
    ] {
        if let Some(value) = obj.get(key) {
            match value.as_bool() {
                Some(enabled) => *target = enabled,
                None => warnings.push(format!("{key} must be a boolean")),
            }
        }
    }

    if let Some(v) = obj.get("worktreeSetup") {
        match v.as_object() {
            Some(entries) => settings.worktree_setup = parse_setup(entries, &mut warnings),
            None => warnings.push("worktreeSetup must be an object".into()),
        }
    }
    if let Some(v) = obj.get("sessionBaselines") {
        match v.as_object() {
            Some(entries) => {
                settings.session_baselines = entries
                    .iter()
                    .filter(|(key, _)| key.parse::<u64>().is_ok())
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
            }
            None => warnings.push("sessionBaselines must be an object".into()),
        }
    }

    if let Some(notes) = obj.get("tidyNotes").and_then(Value::as_object) {
        settings.tidy_notes = notes
            .iter()
            .filter_map(|(id, note)| Some((id.clone(), note.as_str()?.to_string())))
            .take(TIDY_NOTES_MAX)
            .collect();
    }

    if let Some(v) = obj.get("pullRequests") {
        match v.as_object() {
            Some(entries) => {
                settings.merge_confirmed = parse_confirmed(entries);
                settings.tidy_up = parse_tidy_up(entries);
                settings.merge_commands = parse_merge_commands(entries);
            }
            None => warnings.push("pullRequests must be an object".into()),
        }
    }

    if let Some(v) = obj.get("runCommands") {
        if v.is_array() {
            settings.run_commands = sanitize_run_overrides(v);
        } else {
            warnings.push("runCommands must be a list".into());
        }
    }

    if let Some(v) = obj.get("devops") {
        if let Some(ids) = v.get("hiddenProjectIds").and_then(Value::as_array) {
            settings.devops_hidden_project_ids = ids
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        match v.get("refreshMinutes").and_then(Value::as_u64) {
            Some(value @ (1 | 5 | 10 | 15)) => settings.devops_refresh_minutes = value,
            Some(_) => warnings.push("devops.refreshMinutes is not supported".into()),
            None => warnings.push("devops.refreshMinutes must be a number".into()),
        }
    }

    (settings, warnings)
}

fn optional_font(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// The setup commands by folder: blank commands and folders are dropped, and an over-long command is dropped with a warning.
fn parse_setup(
    entries: &Map<String, Value>,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut commands = BTreeMap::new();
    for (folder, raw) in entries {
        let Some(folder) = crate::recent::clean(folder) else {
            continue;
        };
        let Some(command) = raw.as_str().map(str::trim).filter(|text| !text.is_empty()) else {
            continue;
        };
        if command.chars().count() > SETUP_COMMAND_MAX {
            warnings.push(format!(
                "The worktree setup for {folder} is too long and was ignored"
            ));
            continue;
        }
        commands.insert(folder, command.to_string());
    }
    commands
}

/// The folders whose pull request settings say the merge was confirmed once.
fn parse_confirmed(entries: &Map<String, Value>) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|(_, raw)| raw.get("mergeConfirmed").and_then(Value::as_bool) == Some(true))
        .filter_map(|(folder, _)| crate::recent::clean(folder))
        .collect()
}

/// The folders whose pull request settings enable tidy after a merge.
fn parse_tidy_up(entries: &Map<String, Value>) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|(_, raw)| raw.get("tidyUp").and_then(Value::as_bool) == Some(true))
        .filter_map(|(folder, _)| crate::recent::clean(folder))
        .collect()
}

/// The merge commands saved per project; a command that is too long or empty is left out.
fn parse_merge_commands(entries: &Map<String, Value>) -> BTreeMap<String, String> {
    entries
        .iter()
        .filter_map(|(folder, raw)| {
            let command = raw.get("mergeCommand").and_then(Value::as_str)?.trim();
            let usable = !command.is_empty() && command.len() <= MERGE_COMMAND_MAX;
            usable.then(|| Some((crate::recent::clean(folder)?, command.to_string())))?
        })
        .collect()
}

/// How many closed sessions keep their tidy note.
pub const TIDY_NOTES_MAX: usize = 100;

/// The longest merge command kept.
pub const MERGE_COMMAND_MAX: usize = 200;

/// Reads a saved window place; the size must be positive and every number finite.
fn parse_bounds(value: &Value) -> Option<MiniBounds> {
    let read = |key: &str| value.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let (x, y, width, height) = (read("x")?, read("y")?, read("width")?, read("height")?);
    let finite = [x, y, width, height].iter().all(|n| n.is_finite());
    (finite && width > 0.0 && height > 0.0).then_some(MiniBounds {
        x,
        y,
        width,
        height,
    })
}

/// Serializes the `Settings` struct into a pretty-printed JSON string.
pub fn to_json(settings: &Settings) -> String {
    let pull_requests: Map<String, Value> = settings
        .merge_confirmed
        .union(&settings.tidy_up)
        .chain(settings.merge_commands.keys())
        .map(|folder| {
            (
                folder.clone(),
                json!({
                    "mergeConfirmed": settings.merge_confirmed.contains(folder),
                    "tidyUp": settings.tidy_up.contains(folder),
                    "mergeCommand": settings.merge_commands.get(folder).cloned().unwrap_or_default(),
                }),
            )
        })
        .collect();
    let val = json!({
        "shell": settings.shell,
        "tidyNotes": settings.tidy_notes,
        "fontSize": settings.font_size,
        "uiFont": settings.ui_font,
        "codeFont": settings.code_font,
        "arabicFont": settings.arabic_font,
        "theme": settings.theme.id(),
        "accent": settings.accent.id(),
        "confirmClose": settings.confirm_close,
        "folder": settings.folder,
        "recentFolders": settings.recent_folders,
        "notifyNeeds": settings.notify_needs,
        "notificationSound": settings.notification_sound,
        "notifyLongCommands": settings.notify_long_commands,
        "catchUp": settings.catch_up,
        "startHidden": settings.start_hidden,
        "clipboardHistory": settings.clipboard_history,
        "recordSessions": settings.record_sessions,
        "companionEnabled": settings.companion,
        "miniBounds": settings.mini_bounds.map(|b| json!({
            "x": b.x,
            "y": b.y,
            "width": b.width,
            "height": b.height
        })),
        "miniFolded": settings.mini_folded,
        "miniCompact": settings.mini_compact,
        "miniIdleOpen": settings.mini_idle_open,
        "worktreeSetup": settings.worktree_setup,
        "sessionBaselines": settings.session_baselines,
        "pullRequests": pull_requests,
        "runCommands": run_overrides_json(&settings.run_commands),
        "devops": {
            "refreshMinutes": settings.devops_refresh_minutes,
            "hiddenProjectIds": settings.devops_hidden_project_ids
        },
    });

    serde_json::to_string_pretty(&val).unwrap_or_default()
}

/// The saved local commands in the shape the settings file keeps them.
pub(crate) fn run_overrides_json(entries: &[RunOverride]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|entry| {
                let commands: Vec<Value> = entry
                    .commands
                    .iter()
                    .map(|command| {
                        json!({
                            "id": command.id,
                            "name": command.name,
                            "cwd": command.cwd,
                            "shellCommand": command.shell_command
                        })
                    })
                    .collect();
                json!({
                    "projectId": entry.project_id,
                    "folder": entry.folder,
                    "commands": commands
                })
            })
            .collect(),
    )
}
