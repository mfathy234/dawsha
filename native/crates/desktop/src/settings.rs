//! This module provides functionality for parsing and serializing application settings.

use crate::background_image::{clamp_dim, BLUR_DEFAULT, BLUR_MAX, DIM_DEFAULT, DIM_MAX};
use crate::highlights::Highlights;
use crate::saved_prompts::SavedPrompt;
use crate::settings_agent::{opened_json, parse_opened, parse_status, status_json};
pub use crate::settings_agent::{AgentOpened, AgentStatus};
use crate::settings_start::{FullAccess, SessionPreset};
use dawsha_services::run_commands::{sanitize_run_overrides, RunOverride};
use dawsha_system::CloseBehavior;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A rewind still offered for Redo, kept by the agent's own session id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedMark {
    pub agent_session: String,
    pub message: String,
    pub at: Option<i64>,
    pub paths: Vec<String>,
    pub before_undo: Option<String>,
}

impl SavedMark {
    fn parse(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        Some(Self {
            agent_session: text("agentSession")?,
            message: text("message")?,
            at: value.get("at").and_then(Value::as_i64),
            paths: value
                .get("paths")?
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .filter(|path| dawsha_core::local_path::is_local(std::path::Path::new(path)))
                .map(str::to_string)
                .collect(),
            before_undo: text("beforeUndo"),
        })
    }

    fn to_value(&self) -> Value {
        json!({
            "agentSession": self.agent_session,
            "message": self.message,
            "at": self.at,
            "paths": self.paths,
            "beforeUndo": self.before_undo,
        })
    }
}

/// A compared pair that outlives the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCompare {
    pub short: String,
    pub repo: String,
    pub project: String,
    pub prompt: String,
    /// For a pair sharing one folder, each side's session number and start; None for worktrees.
    pub panes: Option<[(u64, u64); 2]>,
}

impl SavedCompare {
    fn parse(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let saved = Self {
            short: text("short")?,
            repo: text("repo")?,
            project: text("project")?,
            prompt: text("prompt")?,
            panes: value.get("panes").and_then(|panes| {
                let side = |at: usize| {
                    let side = panes.get(at)?;
                    Some((side.get(0)?.as_u64()?, side.get(1)?.as_u64()?))
                };
                Some([side(0)?, side(1)?])
            }),
        };
        (dawsha_workspace::is_short_id(&saved.short)
            && dawsha_core::local_path::is_local(std::path::Path::new(&saved.repo)))
        .then_some(saved)
    }

    fn to_value(&self) -> Value {
        json!({
            "short": self.short,
            "repo": self.repo,
            "project": self.project,
            "prompt": self.prompt,
            "panes": self.panes,
        })
    }
}

/// Represents one of the visual themes offered by the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Lantern,
    LanternLight,
    Harbor,
    HarborLight,
    Hearth,
    HearthLight,
    Aurora,
    AuroraLight,
    Blossom,
    BlossomLight,
    Eclipse,
    EclipseLight,
    Reef,
    ReefLight,
    Dusk,
    DuskLight,
    Glacier,
    GlacierLight,
    Fold,
    FoldLight,
    Crystal,
    CrystalLight,
    Notebook,
    NotebookLight,
    Chalkboard,
    ChalkboardLight,
    Corkboard,
    CorkboardLight,
    Frontpage,
    FrontpageLight,
    Pixel,
    PixelLight,
    GridDark,
    DawshaCards,
    GraphiteCards,
    DawshaDaylight,
    DawshaDaylightDark,
    Midnight,
    Graphite,
    SlatePaper,
    Carbon,
    Linden,
    Fog,
    Stone,
    Rain,
}

impl Theme {
    /// Every theme in the appearance picker, in display order.
    pub const ALL: [Self; 45] = [
        Self::Lantern,
        Self::LanternLight,
        Self::Harbor,
        Self::HarborLight,
        Self::Hearth,
        Self::HearthLight,
        Self::Aurora,
        Self::AuroraLight,
        Self::Blossom,
        Self::BlossomLight,
        Self::Eclipse,
        Self::EclipseLight,
        Self::Reef,
        Self::ReefLight,
        Self::Dusk,
        Self::DuskLight,
        Self::Glacier,
        Self::GlacierLight,
        Self::Fold,
        Self::FoldLight,
        Self::Crystal,
        Self::CrystalLight,
        Self::Notebook,
        Self::NotebookLight,
        Self::Chalkboard,
        Self::ChalkboardLight,
        Self::Corkboard,
        Self::CorkboardLight,
        Self::Frontpage,
        Self::FrontpageLight,
        Self::Pixel,
        Self::PixelLight,
        Self::GridDark,
        Self::DawshaCards,
        Self::GraphiteCards,
        Self::DawshaDaylight,
        Self::DawshaDaylightDark,
        Self::Midnight,
        Self::Graphite,
        Self::SlatePaper,
        Self::Carbon,
        Self::Linden,
        Self::Fog,
        Self::Stone,
        Self::Rain,
    ];

    /// The stable identifier saved in settings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Lantern => "lantern",
            Self::LanternLight => "lantern-light",
            Self::Harbor => "harbor",
            Self::HarborLight => "harbor-light",
            Self::Hearth => "hearth",
            Self::HearthLight => "hearth-light",
            Self::Aurora => "aurora",
            Self::AuroraLight => "aurora-light",
            Self::Blossom => "blossom",
            Self::BlossomLight => "blossom-light",
            Self::Eclipse => "eclipse",
            Self::EclipseLight => "eclipse-light",
            Self::Reef => "reef",
            Self::ReefLight => "reef-light",
            Self::Dusk => "dusk",
            Self::DuskLight => "dusk-light",
            Self::Glacier => "glacier",
            Self::GlacierLight => "glacier-light",
            Self::Fold => "fold",
            Self::FoldLight => "fold-light",
            Self::Crystal => "crystal",
            Self::CrystalLight => "crystal-light",
            Self::Notebook => "notebook",
            Self::NotebookLight => "notebook-light",
            Self::Chalkboard => "chalkboard",
            Self::ChalkboardLight => "chalkboard-light",
            Self::Corkboard => "cork-board",
            Self::CorkboardLight => "cork-board-light",
            Self::Frontpage => "front-page",
            Self::FrontpageLight => "front-page-light",
            Self::Pixel => "pixel",
            Self::PixelLight => "pixel-light",
            Self::GridDark => "grid-dark",
            Self::DawshaCards => "dawsha-cards",
            Self::GraphiteCards => "graphite-cards",
            Self::DawshaDaylight => "dawsha-daylight",
            Self::DawshaDaylightDark => "dawsha-daylight-dark",
            Self::Midnight => "midnight",
            Self::Graphite => "graphite",
            Self::SlatePaper => "slate-paper",
            Self::Carbon => "carbon",
            Self::Linden => "linden",
            Self::Fog => "fog",
            Self::Stone => "stone",
            Self::Rain => "rain",
        }
    }

    /// The display name used by Dawsha 1's appearance picker.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lantern => "Lantern",
            Self::LanternLight => "Lantern Light",
            Self::Harbor => "Harbor",
            Self::HarborLight => "Harbor Light",
            Self::Hearth => "Hearth",
            Self::HearthLight => "Hearth Light",
            Self::Aurora => "Aurora",
            Self::AuroraLight => "Aurora Light",
            Self::Blossom => "Blossom",
            Self::BlossomLight => "Blossom Light",
            Self::Eclipse => "Eclipse",
            Self::EclipseLight => "Eclipse Light",
            Self::Reef => "Reef",
            Self::ReefLight => "Reef Light",
            Self::Dusk => "Dusk",
            Self::DuskLight => "Dusk Light",
            Self::Glacier => "Glacier",
            Self::GlacierLight => "Glacier Light",
            Self::Fold => "Fold",
            Self::FoldLight => "Fold Light",
            Self::Crystal => "Crystal",
            Self::CrystalLight => "Crystal Light",
            Self::Notebook => "Notebook",
            Self::NotebookLight => "Notebook Light",
            Self::Chalkboard => "Chalkboard",
            Self::ChalkboardLight => "Chalkboard Light",
            Self::Corkboard => "Cork board",
            Self::CorkboardLight => "Cork board Light",
            Self::Frontpage => "Front page",
            Self::FrontpageLight => "Front page Light",
            Self::Pixel => "Pixel",
            Self::PixelLight => "Pixel Light",
            Self::GridDark => "Dawsha",
            Self::DawshaCards => "Dawsha Cards",
            Self::GraphiteCards => "Graphite Cards",
            Self::DawshaDaylight => "Dawsha Daylight",
            Self::DawshaDaylightDark => "Dawsha Daylight, dark terminal",
            Self::Midnight => "Midnight",
            Self::Graphite => "Graphite",
            Self::SlatePaper => "Slate Paper",
            Self::Carbon => "Carbon",
            Self::Linden => "Linden",
            Self::Fog => "Fog",
            Self::Stone => "Stone",
            Self::Rain => "Rain",
        }
    }

    /// Whether the app surfaces use a light palette.
    pub const fn is_light(self) -> bool {
        matches!(
            self,
            Self::LanternLight
                | Self::HarborLight
                | Self::HearthLight
                | Self::AuroraLight
                | Self::BlossomLight
                | Self::EclipseLight
                | Self::ReefLight
                | Self::DuskLight
                | Self::GlacierLight
                | Self::FoldLight
                | Self::CrystalLight
                | Self::NotebookLight
                | Self::ChalkboardLight
                | Self::FrontpageLight
                | Self::PixelLight
                | Self::CorkboardLight
                | Self::DawshaDaylight
                | Self::DawshaDaylightDark
                | Self::Linden
                | Self::Fog
                | Self::Stone
                | Self::Rain
        )
    }

    /// Resolves current IDs and migrates settings from the former two-theme picker.
    pub fn from_id(value: &str) -> Option<Self> {
        Some(match value {
            "lantern" => Self::Lantern,
            "lantern-light" => Self::LanternLight,
            "harbor" => Self::Harbor,
            "harbor-light" => Self::HarborLight,
            "hearth" => Self::Hearth,
            "hearth-light" => Self::HearthLight,
            "aurora" => Self::Aurora,
            "aurora-light" => Self::AuroraLight,
            "blossom" => Self::Blossom,
            "blossom-light" => Self::BlossomLight,
            "eclipse" => Self::Eclipse,
            "eclipse-light" => Self::EclipseLight,
            "reef" => Self::Reef,
            "reef-light" => Self::ReefLight,
            "dusk" => Self::Dusk,
            "dusk-light" => Self::DuskLight,
            "glacier" => Self::Glacier,
            "glacier-light" => Self::GlacierLight,
            "fold" => Self::Fold,
            "fold-light" => Self::FoldLight,
            "crystal" => Self::Crystal,
            "crystal-light" => Self::CrystalLight,
            "notebook" => Self::Notebook,
            "notebook-light" => Self::NotebookLight,
            "chalkboard" => Self::Chalkboard,
            "chalkboard-light" => Self::ChalkboardLight,
            "cork-board" => Self::Corkboard,
            "cork-board-light" => Self::CorkboardLight,
            "front-page" => Self::Frontpage,
            "front-page-light" => Self::FrontpageLight,
            "pixel" => Self::Pixel,
            "pixel-light" => Self::PixelLight,
            "grid-dark" | "Dark" | "dark" => Self::GridDark,
            "dawsha-cards" => Self::DawshaCards,
            "graphite-cards" => Self::GraphiteCards,
            // Four themes that are gone open as the one closest to them.
            "dawsha-daylight" | "Light" | "light" | "paper" | "github-light" => {
                Self::DawshaDaylight
            }
            "dawsha-daylight-dark" => Self::DawshaDaylightDark,
            "midnight" | "catppuccin-mocha" => Self::Midnight,
            "graphite" => Self::Graphite,
            "slate-paper" | "nord" => Self::SlatePaper,
            "carbon" => Self::Carbon,
            "linden" => Self::Linden,
            "fog" => Self::Fog,
            "stone" => Self::Stone,
            "rain" => Self::Rain,
            _ => return None,
        })
    }

    /// Whether this theme belongs to the Lantern family.
    pub const fn is_lantern(self) -> bool {
        matches!(
            self,
            Self::Lantern
                | Self::LanternLight
                | Self::Harbor
                | Self::HarborLight
                | Self::Hearth
                | Self::HearthLight
                | Self::Aurora
                | Self::AuroraLight
                | Self::Blossom
                | Self::BlossomLight
                | Self::Eclipse
                | Self::EclipseLight
                | Self::Reef
                | Self::ReefLight
                | Self::Dusk
                | Self::DuskLight
                | Self::Glacier
                | Self::GlacierLight
                | Self::Fold
                | Self::FoldLight
                | Self::Crystal
                | Self::CrystalLight
                | Self::Notebook
                | Self::NotebookLight
                | Self::Chalkboard
                | Self::ChalkboardLight
                | Self::Corkboard
                | Self::CorkboardLight
                | Self::Frontpage
                | Self::FrontpageLight
                | Self::Pixel
                | Self::PixelLight
        )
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

/// The tools an agent has on its own session. They act on that session alone, and the checks are only the ones the person
/// picked, so both start on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionToolAccess {
    /// The plan and the person's to-dos.
    pub plan: bool,
    /// The project's checks.
    pub checks: bool,
    /// The tools of `dawsha-notes` turned off, one bit each in the order of `notes_mcp::TOOLS`.
    pub notes_off: u8,
    /// The tools of `dawsha-db` turned off, one bit each in the order of `db_mcp::TOOLS`.
    pub db_off: u8,
    /// The tools of `dawsha-knowledge` turned off, one bit each in the order of `knowledge_mcp::TOOLS`.
    pub knowledge_off: u8,
}

/// The tools of `dawsha-knowledge`, one bit each.
const KNOWLEDGE_BITS: u8 = (1 << dawsha_cli::knowledge_mcp::TOOLS.len()) - 1;

/// The tools of `dawsha-db`, one bit each.
const DB_BITS: u8 = (1 << dawsha_cli::db_mcp::TOOLS.len()) - 1;

/// A connection an agent of a project may always read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbGrant {
    pub connection: String,
    /// The connection's name when it was allowed, for the MCP page.
    pub name: String,
    pub project: String,
}

fn db_grants(value: &serde_json::Value) -> Vec<DbGrant> {
    let text = |entry: &serde_json::Value, key: &str| {
        entry[key]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(DbGrant {
                connection: text(entry, "connection")?,
                name: text(entry, "name").unwrap_or_default(),
                project: text(entry, "project")?,
            })
        })
        .collect()
}

/// The tools of `dawsha-notes`, one bit each.
const NOTE_BITS: u8 = (1 << dawsha_cli::notes_mcp::TOOLS.len()) - 1;

impl SessionToolAccess {
    /// Whether the notes tool at `tool` is on.
    pub fn note_tool(self, tool: usize) -> bool {
        tool < dawsha_cli::notes_mcp::TOOLS.len() && self.notes_off & (1 << tool) == 0
    }

    pub fn any_notes(self) -> bool {
        self.notes_off & NOTE_BITS != NOTE_BITS
    }

    pub fn with_note_tool(self, tool: usize, on: bool) -> Self {
        let bit = 1u8.checked_shl(tool as u32).unwrap_or(0) & NOTE_BITS;
        Self {
            notes_off: if on {
                self.notes_off & !bit
            } else {
                self.notes_off | bit
            },
            ..self
        }
    }

    /// Whether the database tool at `tool` is on.
    pub fn db_tool(self, tool: usize) -> bool {
        tool < dawsha_cli::db_mcp::TOOLS.len() && self.db_off & (1 << tool) == 0
    }

    pub fn any_db(self) -> bool {
        self.db_off & DB_BITS != DB_BITS
    }

    pub fn with_db_tool(self, tool: usize, on: bool) -> Self {
        let bit = 1u8.checked_shl(tool as u32).unwrap_or(0) & DB_BITS;
        Self {
            db_off: if on {
                self.db_off & !bit
            } else {
                self.db_off | bit
            },
            ..self
        }
    }

    /// Whether the facts tool at `tool` is on.
    pub fn knowledge_tool(self, tool: usize) -> bool {
        tool < dawsha_cli::knowledge_mcp::TOOLS.len() && self.knowledge_off & (1 << tool) == 0
    }

    pub fn any_knowledge(self) -> bool {
        self.knowledge_off & KNOWLEDGE_BITS != KNOWLEDGE_BITS
    }

    pub fn with_knowledge_tool(self, tool: usize, on: bool) -> Self {
        let bit = 1u8.checked_shl(tool as u32).unwrap_or(0) & KNOWLEDGE_BITS;
        Self {
            knowledge_off: if on {
                self.knowledge_off & !bit
            } else {
                self.knowledge_off | bit
            },
            ..self
        }
    }

    fn knowledge_off_names(self) -> Vec<&'static str> {
        (0..dawsha_cli::knowledge_mcp::TOOLS.len())
            .filter(|tool| !self.knowledge_tool(*tool))
            .map(|tool| dawsha_cli::knowledge_mcp::TOOLS[tool])
            .collect()
    }

    fn db_off_names(self) -> Vec<&'static str> {
        (0..dawsha_cli::db_mcp::TOOLS.len())
            .filter(|tool| !self.db_tool(*tool))
            .map(|tool| dawsha_cli::db_mcp::TOOLS[tool])
            .collect()
    }

    fn notes_off_names(self) -> Vec<&'static str> {
        (0..dawsha_cli::notes_mcp::TOOLS.len())
            .filter(|tool| !self.note_tool(*tool))
            .map(|tool| dawsha_cli::notes_mcp::TOOLS[tool])
            .collect()
    }

    fn parse(value: &serde_json::Value) -> Self {
        // Anything but a plain "true" in a damaged entry reads as off.
        let plan = value["plan"].as_bool() == Some(true);
        let notes_off = match value.get("notesOff") {
            // A file from before the notes server: someone who keeps agents off their to-dos keeps them off.
            None if plan => 0,
            Some(serde_json::Value::Array(off)) => dawsha_cli::notes_mcp::TOOLS
                .iter()
                .enumerate()
                .filter(|(_, tool)| off.iter().any(|name| name.as_str() == Some(**tool)))
                .fold(0, |bits, (at, _)| bits | (1 << at)),
            _ => NOTE_BITS,
        };
        let db_off = match value.get("dbOff") {
            None if plan => 0,
            Some(serde_json::Value::Array(off)) => dawsha_cli::db_mcp::TOOLS
                .iter()
                .enumerate()
                .filter(|(_, tool)| off.iter().any(|name| name.as_str() == Some(**tool)))
                .fold(0, |bits, (at, _)| bits | (1 << at)),
            _ => DB_BITS,
        };
        let knowledge_off = match value.get("knowledgeOff") {
            None if plan => 0,
            Some(serde_json::Value::Array(off)) => dawsha_cli::knowledge_mcp::TOOLS
                .iter()
                .enumerate()
                .filter(|(_, tool)| off.iter().any(|name| name.as_str() == Some(**tool)))
                .fold(0, |bits, (at, _)| bits | (1 << at)),
            _ => KNOWLEDGE_BITS,
        };
        Self {
            plan,
            checks: value["checks"].as_bool() == Some(true),
            notes_off,
            db_off,
            knowledge_off,
        }
    }
}

impl Default for SessionToolAccess {
    fn default() -> Self {
        Self {
            plan: true,
            checks: true,
            notes_off: 0,
            db_off: 0,
            knowledge_off: 0,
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
    /// The accent swatch picked in Dawsha 1; empty keeps the theme's own.
    pub theme_accent: String,
    /// The Lantern themes' two colours and their glass switch.
    pub lantern: crate::theme::lantern::Prefs,
    pub confirm_close: bool,
    /// The folder new sessions start in; None is the supervisor's own folder.
    pub folder: Option<String>,
    /// Folders used before, most recent first (at most [`RECENT_CAP`]).
    pub recent_folders: Vec<String>,
    /// User-picked project icon files keyed by the project folder.
    pub project_icons: BTreeMap<String, String>,
    /// Optional CLI project names keyed by their canonical folder path.
    pub project_names: BTreeMap<String, String>,
    /// Whether a session that needs the user shows a Windows notification.
    pub notify_needs: bool,
    /// Whether Claude and Codex limit warnings are shown.
    pub warn_usage_limits: bool,
    /// Dawsha 1 compatible saved-account rotation and switch behavior.
    pub account_settings: dawsha_accounts::AccountSettings,
    /// Limit windows already warned about, kept across launches.
    pub warned_usage_windows: Map<String, Value>,
    /// Whether Windows notifications play the system sound (Dawsha 1's `sessionInfo.sound`).
    pub notification_sound: bool,
    /// Whether long completed shell commands show a Windows notification.
    pub notify_long_commands: bool,
    /// Whether returning after a long absence shows waiting and finished agent sessions.
    pub catch_up: bool,
    /// The "While you were away" card, until "Got it".
    pub away_card: Option<crate::away_card::Card>,
    /// Whether Windows startup launches the main window hidden with the tray icon available.
    pub start_hidden: bool,
    /// What the main window's close button does (Dawsha 1's `desktop.closeBehavior`).
    pub close_behavior: CloseBehavior,
    /// Words and patterns that colour terminal lines.
    pub highlights: Highlights,
    /// Whether a finished to-do list is announced.
    pub notify_todo_done: bool,
    /// Whether a to-do step that looks stuck is announced.
    pub notify_todo_stuck: bool,
    /// Whether pull requests of open sessions are checked.
    pub watch_pull_requests: bool,
    /// Whether quiet sessions with an ended pull request move to the Finished sidebar group.
    pub tidy_finished_sessions: bool,
    /// Whether two sessions that change one file are told apart on their panes.
    pub warn_shared_file: bool,
    /// Prompts kept by name for every chat.
    pub saved_prompts: Vec<SavedPrompt>,
    /// Whether a session's tag word takes the tag's colour.
    pub color_sessions_by_tag: bool,
    /// Whether sessions' names, states and times are written down for "The day in 30 seconds".
    pub record_day: bool,
    /// Whether text copied inside Dawsha is kept in the clipboard history (Dawsha 1's `clipboardHistory`).
    pub clipboard_history: bool,
    /// Whether sessions started from now on are recorded by the supervisor.
    pub record_sessions: bool,
    /// Whether a local index of the chats' messages is kept, so they can be searched.
    pub chat_search: bool,
    /// Whether the remote tunnel retries after an unexpected disconnect.
    pub remote_auto_reconnect: bool,
    /// Phone permissions and alerts.
    pub remote: crate::remote_settings::RemoteSettings,
    /// Cloudflare emails a one-time PIN to this address before anyone can open the link. Empty for none.
    pub remote_pin_email: String,
    /// Whether Pip, the companion, is shown in the main window and the Mini window.
    pub companion: bool,
    /// Whether system and background ports are listed with the dev ports.
    pub show_all_ports: bool,
    /// The Board's tab and filters.
    pub board_filters: crate::team_board_saved::BoardFilters,
    /// How Pip looks and behaves.
    pub pip: crate::companion_prefs::PipPrefs,
    /// Whether and where the companion's news is told.
    pub news: crate::news::NewsPrefs,
    /// The Workshop's view, look, scenery and hour.
    pub workshop: crate::workshop::Choices,
    /// Home's cards: which show, their order and sizes.
    pub home_layout: crate::home_layout::HomeLayout,
    /// The person's own to-dos on Home.
    pub home_todos: Vec<crate::home_todos::HomeTodo>,
    /// Home's notes, keyed by day.
    pub home_notes: BTreeMap<String, String>,
    /// Pip's counters for today and its streak.
    pub pip_stats: crate::pip_stats::PipStats,
    /// Where the Mini window was last left, in window pixels; None uses the default place.
    pub mini_bounds: Option<MiniBounds>,
    /// Whether minimising Dawsha opens the Mini window (Dawsha 1's `miniWindow.showOnMinimize`).
    pub mini_on_minimize: bool,
    /// Whether the person has been told that closing left Dawsha in the tray.
    pub tray_notice_shown: bool,
    /// Whether the Mini list is folded under its header.
    pub mini_folded: bool,
    /// Whether Mini rows show only one line.
    pub mini_compact: bool,
    /// Whether idle and ended sessions are shown in Mini.
    pub mini_idle_open: bool,
    /// The setup command run in a new worktree of each folder, keyed by folder (Dawsha 1's per-project `worktreeSetup`).
    pub worktree_setup: BTreeMap<String, String>,
    /// Folders whose merge-when-green the person already agreed to, so it is asked once per folder.
    pub merge_confirmed: BTreeSet<String>,
    /// Folders whose GitHub pull requests should tidy their session/worktree after merge or close.
    pub tidy_up: BTreeSet<String>,
    /// The merge command of a project, when it is not the default.
    pub merge_commands: BTreeMap<String, String>,
    /// Why a saved session was closed by a tidy-up, by agent session id.
    pub tidy_notes: BTreeMap<String, String>,
    /// The local run commands the user saved for each checkout, kept under `runCommands` as Dawsha 1 keeps them.
    pub run_commands: Vec<RunOverride>,
    /// Provider projects hidden on the Team Board.
    pub devops_hidden_project_ids: Vec<String>,
    /// Minutes between private provider refreshes.
    pub devops_refresh_minutes: u64,
    /// The person's names and links for tickets on the Work page.
    pub ticket_notes: crate::work_notes::TicketNotes,
    /// Height of the Files bottom panel in pixels.
    pub files_panel_height: f32,
    /// Whether the Files bottom panel is expanded.
    pub files_panel_open: bool,
    /// Width of the Files explorer in pixels.
    pub files_explorer_width: f32,
    /// Width of the Files inspector in pixels.
    pub files_inspector_width: f32,
    /// Whether the Files explorer is hidden.
    pub files_explorer_hidden: bool,
    /// Whether the Files inspector is hidden.
    pub files_inspector_hidden: bool,
    /// Whether the Files tree shows git-ignored files.
    pub files_show_ignored: bool,
    /// The Files editor's own text size.
    pub files_editor_font_size: u8,
    /// Whether the Files editor wraps long lines.
    pub files_editor_wrap: bool,
    /// Whether saving a file reruns its tests.
    pub files_tests_rerun: bool,
    /// Git starting points keyed by supervisor session id, saved with the session workspace.
    pub session_baselines: BTreeMap<String, serde_json::Value>,
    /// The checks that run after a reply, by project id (Dawsha 1's `turnChecks`).
    pub turn_checks: BTreeMap<String, dawsha_turns::checks::TurnChecksConfig>,
    /// The projects whose sessions try the app and leave pictures, by project id.
    pub tried_projects: std::collections::BTreeSet<String>,
    /// "Tell me early" on the Usage page.
    pub tell_early: crate::tell_early::TellEarly,
    /// Which agents start without their permission questions.
    pub full_access: FullAccess,
    /// Sessions kept under a name to start again.
    pub presets: Vec<SessionPreset>,
    /// Line length and ligatures.
    pub terminal_text: crate::settings_terminal::TerminalText,
    /// Dawsha 1's warm tone: neutral greys in place of blue greys.
    pub warm_tone: bool,
    /// Whether the window buttons stand in Dawsha's own bar in place of Windows' title bar.
    pub merged_title_bar: bool,
    /// How large the folded sidebar's project icons are.
    pub rail_icons: crate::appearance::RailIcons,
    /// Dawsha 1's pane style and frame.
    pub appearance: crate::appearance::Appearance,
    /// The pages hidden from the bar.
    pub pages: crate::page_bar::PagePrefs,
    /// The smaller Settings rows.
    pub more: crate::settings_more::More,
    /// Whether installed builds look for new versions by themselves.
    pub auto_update_check: bool,
    /// Which releases the update check offers.
    pub update_channel: crate::update_check::Channel,
    /// The newest version whose release notes were offered.
    pub last_seen_version: Option<String>,
    /// The "Agents controlling Dawsha" switches.
    pub agent_status: AgentStatus,
    /// Whether regular agent chats may see their project's missions and create unapproved drafts.
    pub mission_agent_access: bool,
    /// Whether agents may use the plan and checks tools of their own session.
    pub session_tools: SessionToolAccess,
    /// The connections the person let a project's agents always read.
    pub db_grants: Vec<DbGrant>,
    /// Which projects share facts with their sessions, and with whom.
    pub knowledge: crate::knowledge_settings::KnowledgeSettings,
    /// Which sources the Orchestrator's inbox collects.
    pub inbox_sources: crate::factory_settings::InboxSources,
    /// Where `dawsha-factory` is on; nowhere until the person says so.
    pub factory_tools: crate::factory_settings::FactoryTools,
    /// Which tools of `dawsha-app` are on.
    pub app_tools: crate::app_tools_settings::AppTools,
    /// The Orchestrator's switches.
    pub orchestrator: crate::orchestrator_settings::OrchestratorSettings,
    /// Which agent takes over at a usage limit, and whether it asks first.
    pub limit_switch: crate::limit_switch::LimitSwitch,
    /// Dawsha 1's `http`: what agents may do with the HTTP workspace.
    pub http: dawsha_http::agent::AgentSettings,
    /// Review comments on changed lines (Dawsha 1's `reviewDrafts`).
    pub review_drafts: Vec<crate::review_drafts::ReviewDraft>,
    /// Which saved account a Claude conversation runs on, oldest first, for those not on the main one.
    pub conversation_accounts: Vec<(String, String)>,
    /// Panes opened by an agent, keyed like `session_baselines`.
    pub agent_opened: BTreeMap<String, AgentOpened>,
    /// Compared pairs that started in their own worktrees, so their bar survives a restart.
    pub compares: Vec<SavedCompare>,
    pub rewind_mark: Option<SavedMark>,
    /// The leftover-worktree count each project was last offered a cleanup at.
    pub cleanup_offered: BTreeMap<String, u64>,
    /// The projects and how the sidebar was left.
    pub sidebar: crate::frame::project::SidebarPrefs,
    /// The Projects page's tasks (Dawsha 1's `tasks`).
    pub tasks: Vec<crate::project_tasks::Task>,
    /// The user's own shortcuts by command id (Dawsha 1's `keybindings`).
    pub keybindings: crate::shortcuts::Overrides,
    /// The key that opens the command palette (Dawsha 1's `paletteShortcut`).
    pub palette_shortcut: String,
    /// Whether the global window picture shortcut is active.
    pub snap_window: bool,
    /// Shortcut used to capture the foreground window.
    pub snap_window_key: String,
    /// The commands lately run from the palette, newest first.
    pub palette_recent: Vec<String>,
    /// The picture behind the session panes (Dawsha 1's `theme.image`).
    pub background_image: BackgroundImage,
    /// Session names, tags, pins, notes, snoozes and spending limits.
    pub care: crate::care::Store,
    /// The Sessions page: its layout, grid style, dimming and Side panel.
    pub sessions: crate::sessions_prefs::SessionsPrefs,
    /// The saved named layouts (Dawsha 1's `layouts`), kept as they were written.
    pub layouts: Vec<Value>,
    /// Scheduled runs and the prompt queue.
    pub automation: crate::automation::saved::Automation,
}

/// The background picture: the file it comes from, whether it shows, and how much the panes dim it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundImage {
    /// Whether the picture shows; never true without a path.
    pub enabled: bool,
    /// The picture file the user chose, kept where it is as Dawsha 1 keeps it.
    pub path: Option<String>,
    /// The dim over the picture, in percent from 0 to [`DIM_MAX`].
    pub dim: u8,
    /// The blur over the picture, in pixels from 0 to [`BLUR_MAX`] (Dawsha 1's `blur`).
    pub blur: u8,
}

impl Default for BackgroundImage {
    fn default() -> Self {
        Self {
            enabled: false,
            path: None,
            dim: DIM_DEFAULT,
            blur: BLUR_DEFAULT,
        }
    }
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

impl Settings {
    /// The saved account a Claude conversation runs on; None for the main one.
    pub fn account_of(&self, conversation: &str) -> Option<&str> {
        let mut kept = self.conversation_accounts.iter();
        let found = kept.find(|(id, _)| id == conversation);
        found.map(|(_, account)| account.as_str())
    }

    /// The added projects' folders: recently used first, then the rest in sidebar order.
    pub fn project_folders(&self) -> Vec<String> {
        let added = self.sidebar.projects.iter().map(|project| &project.folder);
        let mut folders: Vec<String> = Vec::new();
        for folder in self.recent_folders.iter().chain(added) {
            let new = crate::recent::clean(folder).is_some()
                && !dawsha_workspace::is_preset_worktree(folder)
                && !folders.iter().any(|held| crate::recent::same(held, folder));
            if new {
                folders.push(folder.clone());
            }
        }
        folders
    }
}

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
            theme_accent: String::new(),
            lantern: crate::theme::lantern::Prefs::default(),
            confirm_close: true,
            folder: None,
            recent_folders: Vec::new(),
            project_icons: BTreeMap::new(),
            project_names: BTreeMap::new(),
            notify_needs: true,
            warn_usage_limits: true,
            account_settings: dawsha_accounts::default_account_settings(),
            warned_usage_windows: Map::new(),
            notification_sound: false,
            notify_long_commands: true,
            catch_up: false,
            away_card: None,
            start_hidden: false,
            close_behavior: CloseBehavior::Quit,
            highlights: Highlights::default(),
            notify_todo_done: true,
            notify_todo_stuck: true,
            watch_pull_requests: true,
            tidy_finished_sessions: true,
            warn_shared_file: true,
            saved_prompts: Vec::new(),
            color_sessions_by_tag: true,
            record_day: true,
            clipboard_history: true,
            record_sessions: false,
            chat_search: true,
            remote_auto_reconnect: true,
            remote: Default::default(),
            remote_pin_email: String::new(),
            companion: true,
            pip: Default::default(),
            news: Default::default(),
            workshop: Default::default(),
            show_all_ports: false,
            board_filters: Default::default(),
            home_layout: Default::default(),
            pip_stats: Default::default(),
            home_todos: Vec::new(),
            home_notes: BTreeMap::new(),
            mini_bounds: None,
            mini_on_minimize: false,
            tray_notice_shown: false,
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
            ticket_notes: Default::default(),
            files_panel_height: 220.0,
            files_panel_open: false,
            files_explorer_width: 280.0,
            files_inspector_width: 260.0,
            files_explorer_hidden: false,
            files_inspector_hidden: false,
            files_show_ignored: false,
            files_editor_font_size: crate::app::files::editor_actions::FONT_DEFAULT,
            files_editor_wrap: false,
            files_tests_rerun: false,
            session_baselines: BTreeMap::new(),
            review_drafts: Vec::new(),
            turn_checks: BTreeMap::new(),
            tried_projects: Default::default(),
            tell_early: Default::default(),
            full_access: Default::default(),
            presets: Vec::new(),
            terminal_text: Default::default(),
            warm_tone: false,
            merged_title_bar: true,
            rail_icons: Default::default(),
            appearance: Default::default(),
            pages: Default::default(),
            more: Default::default(),
            auto_update_check: true,
            update_channel: crate::update_check::Channel::Stable,
            last_seen_version: None,
            agent_status: AgentStatus::default(),
            mission_agent_access: false,
            session_tools: SessionToolAccess::default(),
            knowledge: Default::default(),
            inbox_sources: Default::default(),
            factory_tools: Default::default(),
            app_tools: Default::default(),
            db_grants: Vec::new(),
            orchestrator: Default::default(),
            limit_switch: Default::default(),
            http: Default::default(),
            conversation_accounts: Vec::new(),
            agent_opened: BTreeMap::new(),
            compares: Vec::new(),
            rewind_mark: None,
            cleanup_offered: BTreeMap::new(),
            sidebar: Default::default(),
            tasks: Vec::new(),
            keybindings: Default::default(),
            palette_shortcut: crate::shortcuts::DEFAULT_PALETTE_SHORTCUT.into(),
            snap_window: false,
            snap_window_key: crate::snap::DEFAULT_SHORTCUT.into(),
            palette_recent: Vec::new(),
            background_image: BackgroundImage::default(),
            care: Default::default(),
            sessions: Default::default(),
            layouts: Vec::new(),
            automation: Default::default(),
        }
    }
}

/// How long a worktree setup command may be, in characters (the same limit as Dawsha 1's editor).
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

/// The defaults for a file that says nothing readable; nothing switches agents by itself then.
fn unreadable(why: &str) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    settings.limit_switch.how = crate::limit_switch::How::Ask;
    (settings, vec![why.to_string()])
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
            return unreadable("Invalid JSON structure");
        }
    };

    let obj = match val.as_object() {
        Some(o) => o,
        None => {
            return unreadable("JSON must be an object");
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

    settings.sessions = crate::sessions_prefs::read(obj);
    settings.layouts = crate::layouts::read_saved(obj.get("layouts"));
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

    if let Some(v) = obj.get("themeAccent") {
        match v.as_str() {
            Some(value) => settings.theme_accent = crate::theme::swatch_id(value).to_string(),
            None => warnings.push("themeAccent must be a string".into()),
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

    if let Some(v) = obj.get("snapWindowKey").and_then(Value::as_str) {
        if crate::snap::parse_shortcut(v).is_ok() {
            settings.snap_window_key = v.to_owned();
        } else {
            warnings.push("snapWindowKey is not a supported shortcut".into());
        }
    }
    if let Some(v) = obj.get("snapWindow") {
        match v.as_bool() {
            Some(enabled) => settings.snap_window = enabled,
            None => warnings.push("snapWindow must be a boolean".into()),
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

    if let Some(v) = obj.get("warnUsageLimits") {
        match v.as_bool() {
            Some(enabled) => settings.warn_usage_limits = enabled,
            None => warnings.push("warnUsageLimits must be a boolean".into()),
        }
    }
    settings.warned_usage_windows = dawsha_system::sanitize_warned_windows(
        obj.get("warnedUsageWindows").unwrap_or(&Value::Null),
    )
    .into_iter()
    .map(|(id, window)| {
        (
            id,
            json!({ "resetsAt": window.resets_at, "threshold": window.threshold }),
        )
    })
    .collect();
    settings.account_settings =
        dawsha_accounts::sanitize_account_settings(obj.get("accounts").unwrap_or(&Value::Null));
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

    settings.away_card = obj
        .get("awayCard")
        .and_then(crate::away_card::Card::from_value);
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

    if let Some(v) = obj.get("desktop") {
        settings.close_behavior = dawsha_system::sanitize_desktop_settings(v).close_behavior;
    }

    if let Some(v) = obj.get("highlights") {
        settings.highlights = crate::highlights::sanitize(v);
    }
    for (key, target) in [
        ("notifyTodoDone", &mut settings.notify_todo_done),
        ("notifyTodoStuck", &mut settings.notify_todo_stuck),
        ("watchPullRequests", &mut settings.watch_pull_requests),
        ("tidyFinishedSessions", &mut settings.tidy_finished_sessions),
        ("warnSharedFile", &mut settings.warn_shared_file),
    ] {
        if let Some(value) = obj.get(key) {
            match value.as_bool() {
                Some(on) => *target = on,
                None => warnings.push(format!("{key} must be a boolean")),
            }
        }
    }
    if let Some(v) = obj.get("savedPrompts") {
        settings.saved_prompts = crate::saved_prompts::sanitize(v);
    }
    if let Some(v) = obj.get("recordDay") {
        match v.as_bool() {
            Some(b) => settings.record_day = b,
            None => warnings.push("recordDay must be a boolean".into()),
        }
    }
    if let Some(v) = obj.get("colorSessionsByTag") {
        match v.as_bool() {
            Some(b) => settings.color_sessions_by_tag = b,
            None => warnings.push("colorSessionsByTag must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("clipboardHistory") {
        match v.as_bool() {
            Some(b) => settings.clipboard_history = b,
            None => warnings.push("clipboardHistory must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("chatSearch") {
        match v.as_bool() {
            Some(b) => settings.chat_search = b,
            None => warnings.push("chatSearch must be a boolean".into()),
        }
    }
    if let Some(v) = obj.get("recordSessions") {
        match v.as_bool() {
            Some(b) => settings.record_sessions = b,
            None => warnings.push("recordSessions must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("remoteAccess") {
        settings.remote = crate::remote_settings::parse(v, &mut warnings);
        settings.remote_pin_email = v["allowedEmail"]
            .as_str()
            .filter(|email| email.len() <= 254)
            .unwrap_or_default()
            .trim()
            .to_string();
    }

    if let Some(v) = obj.get("remoteAccessAutoReconnect") {
        match v.as_bool() {
            Some(enabled) => settings.remote_auto_reconnect = enabled,
            None => warnings.push("remoteAccessAutoReconnect must be a boolean".into()),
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

    if let Some(v) = obj.get("projectIcons") {
        match v.as_object() {
            Some(entries) => {
                settings.project_icons = entries
                    .iter()
                    .filter_map(|(folder, value)| {
                        let clean = crate::recent::clean(folder)?;
                        let path = value.as_str()?.trim();
                        (!path.is_empty()).then(|| (clean, path.to_string()))
                    })
                    .collect();
            }
            None => warnings.push("projectIcons must be an object".into()),
        }
    }
    if let Some(v) = obj.get("projectNames") {
        match v.as_object() {
            Some(entries) => {
                settings.project_names = entries
                    .iter()
                    .filter_map(|(folder, name)| {
                        let folder = crate::recent::clean(folder)?;
                        let name = name.as_str()?.trim();
                        (!name.is_empty()).then(|| (folder, name.to_string()))
                    })
                    .collect();
                if settings.project_names.len() != entries.len() {
                    warnings.push("projectNames must map folders to non-empty names".into());
                }
            }
            None => warnings.push("projectNames must be an object".into()),
        }
    }

    if let Some(v) = obj.get("homeLayout") {
        settings.home_layout = crate::home_layout::HomeLayout::from_value(v);
    }
    if let Some(v) = obj.get("showAllPorts") {
        settings.show_all_ports = v.as_bool().unwrap_or(false);
    }
    if let Some(v) = obj.get("boardFilters") {
        settings.board_filters = crate::team_board_saved::BoardFilters::from_value(v);
    }
    if let Some(v) = obj.get("companion") {
        settings.pip = crate::companion_prefs::PipPrefs::from_value(v);
    }
    let word = |key: &str| obj.get(key).and_then(Value::as_str);
    settings.news = crate::news::NewsPrefs {
        show: crate::news::Show::from_id(word("newsShow")),
        place: crate::news::Place::from_id(word("newsWhere")),
    };
    settings.workshop = crate::workshop::Choices {
        view: crate::workshop::Mode::from_id(word("workshopView")),
        decor: crate::workshop::Decor::from_id(word("workshopLook")),
        scenery: crate::workshop::Scenery::from_id(word("workshopScenery")),
        light: crate::workshop::Light::from_id(word("workshopLight")),
    };
    if let Some(v) = obj.get("homeTodos") {
        settings.home_todos = crate::home_todos::parse(v);
    }
    if let Some(v) = obj.get("homeNotes") {
        settings.home_notes = crate::home_todos::parse_notes(v);
    }
    if let Some(v) = obj.get("pipStats") {
        settings.pip_stats = crate::pip_stats::PipStats::from_value(v);
    }

    if let Some(v) = obj.get("companionEnabled") {
        match v.as_bool() {
            Some(b) => settings.companion = b,
            None => warnings.push("companionEnabled must be a boolean".into()),
        }
    }

    settings.mini_on_minimize = obj
        .get("miniWindow")
        .and_then(|mini| mini.get("showOnMinimize"))
        .and_then(Value::as_bool)
        == Some(true);
    settings.tray_notice_shown = obj.get("trayNoticeShown").and_then(Value::as_bool) == Some(true);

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
    if let Some(v) = obj.get("backgroundImage") {
        match v.as_object() {
            Some(entries) => settings.background_image = parse_background(entries, &mut warnings),
            None => warnings.push("backgroundImage must be an object".into()),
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

    if let Some(projects) = obj.get("triedProjects").and_then(Value::as_array) {
        settings.tried_projects = projects
            .iter()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
    }

    if let Some(entries) = obj.get("turnChecks").and_then(|v| v.as_object()) {
        settings.turn_checks = entries
            .iter()
            .filter_map(|(folder, value)| {
                let command_ids: Vec<String> = value
                    .get("commandIds")?
                    .as_array()?
                    .iter()
                    .filter_map(|id| id.as_str().map(str::to_owned))
                    .take(dawsha_turns::checks::MAX_CHECKS)
                    .collect();
                let auto_send = value.get("autoSend").and_then(|v| v.as_bool()) == Some(true);
                let config = dawsha_turns::checks::TurnChecksConfig {
                    command_ids,
                    auto_send,
                };
                Some((folder.clone(), config))
            })
            .collect();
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
    if let Some(v) = obj.get("filesPanelHeight") {
        match v.as_f64().filter(|height| height.is_finite()) {
            Some(height) => settings.files_panel_height = height.clamp(160.0, 2000.0) as f32,
            None => warnings.push("filesPanelHeight must be a finite number".into()),
        }
    }
    if let Some(v) = obj.get("filesPanelOpen") {
        match v.as_bool() {
            Some(open) => settings.files_panel_open = open,
            None => warnings.push("filesPanelOpen must be a boolean".into()),
        }
    }
    if let Some(size) = obj.get("filesEditorFontSize").and_then(Value::as_u64) {
        let range = crate::app::files::editor_actions::FONT_RANGE;
        settings.files_editor_font_size =
            size.clamp(u64::from(*range.start()), u64::from(*range.end())) as u8;
    }
    for (key, target) in [
        ("filesExplorerHidden", &mut settings.files_explorer_hidden),
        ("filesInspectorHidden", &mut settings.files_inspector_hidden),
        ("filesShowIgnored", &mut settings.files_show_ignored),
    ] {
        if let Some(on) = obj.get(key).and_then(Value::as_bool) {
            *target = on;
        }
    }
    if let Some(wrap) = obj.get("filesEditorWrap").and_then(Value::as_bool) {
        settings.files_editor_wrap = wrap;
    }
    if let Some(rerun) = obj.get("filesTestsRerun").and_then(Value::as_bool) {
        settings.files_tests_rerun = rerun;
    }
    for (key, target, min, max, fallback) in [
        (
            "filesExplorerWidth",
            &mut settings.files_explorer_width,
            200.0,
            560.0,
            280.0,
        ),
        (
            "filesInspectorWidth",
            &mut settings.files_inspector_width,
            200.0,
            520.0,
            260.0,
        ),
    ] {
        if let Some(value) = obj.get(key) {
            match value.as_f64().filter(|width| width.is_finite()) {
                Some(width) => *target = width.round().clamp(min, max) as f32,
                None => {
                    *target = fallback;
                    warnings.push(format!("{key} must be a finite number"));
                }
            }
        }
    }
    settings.ticket_notes = crate::work_notes::TicketNotes::parse(obj, &mut warnings);
    parse_shortcuts(obj, &mut settings);
    settings.review_drafts = crate::review_drafts::parse(obj.get("reviewDrafts"));
    settings.care = crate::care::Store::parse(obj, &mut warnings);
    settings.tasks = crate::project_tasks::parse(obj);

    settings.sidebar = crate::frame::project::SidebarPrefs::parse(
        obj,
        &settings.recent_folders,
        settings.folder.as_deref(),
        &mut warnings,
    );
    (settings.full_access, settings.presets) = crate::settings_start::parse(obj);
    settings.terminal_text = crate::settings_terminal::parse(obj);
    settings.warm_tone = crate::theme::tone::parse(obj);
    settings.merged_title_bar = crate::appearance::parse_merged(obj);
    settings.rail_icons = crate::appearance::parse_rail(obj);
    settings.lantern = crate::theme::lantern::parse(obj);
    settings.appearance = crate::appearance::parse(obj);
    settings.pages = crate::page_bar::PagePrefs::parse(obj);
    settings.more = crate::settings_more::parse(obj);
    (settings.auto_update_check, settings.last_seen_version) = crate::whats_new::parse(obj);
    if obj.get("updateChannel").and_then(Value::as_str) == Some("preview") {
        settings.update_channel = crate::update_check::Channel::Preview;
    }
    if let Some(v) = obj.get("agentStatus") {
        match v.as_object() {
            Some(entries) => {
                if entries.values().any(|value| !value.is_boolean()) {
                    warnings.push("agentStatus switches must be booleans".into());
                }
                settings.agent_status = parse_status(v);
            }
            None => warnings.push("agentStatus must be an object".into()),
        }
    }
    if let Some(v) = obj.get("sessionAgentTools") {
        settings.session_tools = SessionToolAccess::parse(v);
    }
    if let Some(v) = obj.get("dbAgentAllowed") {
        settings.db_grants = db_grants(v);
    }
    if let Some(v) = obj.get("knowledge") {
        settings.knowledge = crate::knowledge_settings::KnowledgeSettings::parse(v);
    }
    if let Some(v) = obj.get("inboxSources") {
        settings.inbox_sources = crate::factory_settings::InboxSources::parse(v);
    }
    if let Some(v) = obj.get("factoryTools") {
        settings.factory_tools = crate::factory_settings::FactoryTools::parse(v);
    }
    if let Some(v) = obj.get("tellEarly") {
        settings.tell_early = crate::tell_early::TellEarly::parse(v);
    }
    if let Some(v) = obj.get("appTools") {
        settings.app_tools = crate::app_tools_settings::AppTools::parse(v);
    }
    if let Some(v) = obj.get("orchestrator") {
        settings.orchestrator = crate::orchestrator_settings::OrchestratorSettings::from_json(v);
    }
    if let Some(v) = obj.get("limitSwitch") {
        settings.limit_switch = crate::limit_switch::LimitSwitch::parse(v);
    }
    if let Some(v) = obj.get("missionAgentAccess") {
        match v.as_bool() {
            Some(b) => settings.mission_agent_access = b,
            None => warnings.push("missionAgentAccess must be a boolean".into()),
        }
    }
    if let Some(v) = obj.get("http") {
        settings.http = crate::settings_http::parse(v, &mut warnings);
    }
    if let Some(v) = obj.get("agentOpened") {
        match v.as_object() {
            Some(entries) => settings.agent_opened = parse_opened(entries),
            None => warnings.push("agentOpened must be an object".into()),
        }
    }
    if let Some(v) = obj.get("conversationAccounts") {
        match serde_json::from_value::<Vec<(String, String)>>(v.clone()) {
            Ok(entries) => settings.conversation_accounts = entries,
            Err(_) => warnings.push("conversationAccounts must be a list of pairs".into()),
        }
    }
    if let Some(v) = obj.get("nativeCompares") {
        match v.as_array() {
            Some(entries) => {
                settings.compares = entries.iter().filter_map(SavedCompare::parse).collect();
            }
            None => warnings.push("nativeCompares must be an array".into()),
        }
    }
    if let Some(v) = obj.get("nativeRewindMark") {
        settings.rewind_mark = SavedMark::parse(v);
    }
    if let Some(entries) = obj.get("worktreeCleanupOffered").and_then(Value::as_object) {
        settings.cleanup_offered = entries
            .iter()
            .filter_map(|(id, count)| Some((id.clone(), count.as_u64()?)))
            .collect();
    }

    settings.automation = crate::automation::saved::Automation::parse(obj, &mut warnings);

    (settings, warnings)
}

fn parse_shortcuts(obj: &Map<String, Value>, settings: &mut Settings) {
    if let Some(raw) = obj.get("keybindings") {
        settings.keybindings = crate::shortcuts::sanitize_keybindings(raw);
    }
    if let Some(binding) = obj
        .get("paletteShortcut")
        .and_then(Value::as_str)
        .and_then(crate::shortcuts::parse_shortcut)
    {
        settings.palette_shortcut = crate::shortcuts::format_shortcut(&binding);
    }
    if let Some(items) = obj.get("paletteRecent").and_then(Value::as_array) {
        settings.palette_recent = items
            .iter()
            .filter_map(Value::as_str)
            .take(2 * crate::palette::RECENT_LIMIT)
            .map(str::to_string)
            .collect();
    }
}

fn parse_background(entries: &Map<String, Value>, warnings: &mut Vec<String>) -> BackgroundImage {
    let path = match entries.get("path") {
        Some(Value::String(path)) if !path.trim().is_empty() => Some(path.trim().to_string()),
        _ => None,
    };
    let dim = match entries.get("dim") {
        None => DIM_DEFAULT,
        Some(value) => match value.as_u64() {
            Some(dim) => clamp_dim(u8::try_from(dim).unwrap_or(DIM_MAX)),
            None => {
                warnings.push("backgroundImage dim must be a number".into());
                DIM_DEFAULT
            }
        },
    };
    let enabled = match entries.get("enabled") {
        Some(Value::Bool(enabled)) => *enabled && path.is_some(),
        _ => false,
    };
    let blur = match entries.get("blur") {
        None => BLUR_DEFAULT,
        Some(value) => match value.as_u64() {
            Some(blur) => u8::try_from(blur).unwrap_or(BLUR_MAX).min(BLUR_MAX),
            None => {
                warnings.push("backgroundImage blur must be a number".into());
                BLUR_DEFAULT
            }
        },
    };
    BackgroundImage {
        enabled,
        path,
        dim,
        blur,
    }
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

fn remote_access_json(settings: &Settings) -> serde_json::Value {
    let mut saved = settings.remote.to_json();
    saved["allowedEmail"] = settings.remote_pin_email.clone().into();
    saved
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
    let mut val = json!({
        "shell": settings.shell,
        "layouts": settings.layouts,
        "tidyNotes": settings.tidy_notes,
        "fontSize": settings.font_size,
        "uiFont": settings.ui_font,
        "codeFont": settings.code_font,
        "arabicFont": settings.arabic_font,
        "theme": settings.theme.id(),
        "accent": settings.accent.id(),
        "themeAccent": settings.theme_accent,
        "confirmClose": settings.confirm_close,
        "folder": settings.folder,
        "recentFolders": settings.recent_folders,
        "projectIcons": settings.project_icons,
        "projectNames": settings.project_names,
        "notifyNeeds": settings.notify_needs,
        "warnUsageLimits": settings.warn_usage_limits,
        "accounts": account_settings_json(&settings.account_settings),
        "warnedUsageWindows": settings.warned_usage_windows,
        "notificationSound": settings.notification_sound,
        "notifyLongCommands": settings.notify_long_commands,
        "catchUp": settings.catch_up,
        "startHidden": settings.start_hidden,
        "desktop": {
            "closeBehavior": match settings.close_behavior {
                CloseBehavior::Quit => "quit",
                CloseBehavior::Tray => "tray",
            },
            "startHidden": settings.start_hidden
        },
        "highlights": crate::highlights::to_value(&settings.highlights),
        "notifyTodoDone": settings.notify_todo_done,
        "notifyTodoStuck": settings.notify_todo_stuck,
        "watchPullRequests": settings.watch_pull_requests,
        "savedPrompts": crate::saved_prompts::to_value(&settings.saved_prompts),
        "colorSessionsByTag": settings.color_sessions_by_tag,
        "clipboardHistory": settings.clipboard_history,
        "recordSessions": settings.record_sessions,
        "chatSearch": settings.chat_search,
        "remoteAccessAutoReconnect": settings.remote_auto_reconnect,
        "remoteAccess": remote_access_json(settings),
        "companionEnabled": settings.companion,
        "companion": settings.pip.to_value(),
        "showAllPorts": settings.show_all_ports,
        "boardFilters": settings.board_filters.to_value(),
        "homeLayout": settings.home_layout.to_value(),
        "pipStats": settings.pip_stats.to_value(),
        "homeTodos": crate::home_todos::to_value(&settings.home_todos),
        "homeNotes": settings.home_notes,
        "miniBounds": settings.mini_bounds.map(|b| json!({
            "x": b.x,
            "y": b.y,
            "width": b.width,
            "height": b.height
        })),
        "miniWindow": { "showOnMinimize": settings.mini_on_minimize },
        "trayNoticeShown": settings.tray_notice_shown,
        "miniFolded": settings.mini_folded,
        "miniCompact": settings.mini_compact,
        "miniIdleOpen": settings.mini_idle_open,
        "worktreeSetup": settings.worktree_setup,
        "sessionBaselines": settings.session_baselines,
        "reviewDrafts": crate::review_drafts::to_json(&settings.review_drafts),
        "keybindings": settings.keybindings,
        "paletteShortcut": settings.palette_shortcut,
        "paletteRecent": settings.palette_recent,
        "pullRequests": pull_requests,
        "runCommands": run_overrides_json(&settings.run_commands),
        "agentStatus": status_json(&settings.agent_status),
        "orchestrator": settings.orchestrator.to_json(),
        "missionAgentAccess": settings.mission_agent_access,
        "sessionAgentTools": {
            "plan": settings.session_tools.plan,
            "checks": settings.session_tools.checks,
            "notesOff": settings.session_tools.notes_off_names(),
            "dbOff": settings.session_tools.db_off_names(),
            "knowledgeOff": settings.session_tools.knowledge_off_names()
        },
        "knowledge": settings.knowledge.to_json(),
        "dbAgentAllowed": settings.db_grants.iter().map(|grant| serde_json::json!({
            "connection": grant.connection, "name": grant.name, "project": grant.project
        })).collect::<Vec<_>>(),
        "http": crate::settings_http::to_json(&settings.http),
        "agentOpened": opened_json(&settings.agent_opened),
        "nativeCompares": settings.compares.iter().map(SavedCompare::to_value).collect::<Vec<_>>(),
        "nativeRewindMark": settings.rewind_mark.as_ref().map(SavedMark::to_value),
        "worktreeCleanupOffered": settings.cleanup_offered,
        "devops": {
            "refreshMinutes": settings.devops_refresh_minutes,
            "hiddenProjectIds": settings.devops_hidden_project_ids
        },
        "filesPanelHeight": settings.files_panel_height,
        "filesPanelOpen": settings.files_panel_open,
        "filesExplorerWidth": settings.files_explorer_width,
        "filesInspectorWidth": settings.files_inspector_width,
        "filesExplorerHidden": settings.files_explorer_hidden,
        "filesInspectorHidden": settings.files_inspector_hidden,
        "filesShowIgnored": settings.files_show_ignored,
        "filesEditorFontSize": settings.files_editor_font_size,
        "filesEditorWrap": settings.files_editor_wrap,
        "filesTestsRerun": settings.files_tests_rerun,
        "backgroundImage": {
            "enabled": settings.background_image.enabled,
            "path": settings.background_image.path,
            "dim": settings.background_image.dim,
            "blur": settings.background_image.blur
        }
    });
    // The macro above is at its limit of keys.
    val["tidyFinishedSessions"] = json!(settings.tidy_finished_sessions);
    val["warnSharedFile"] = settings.warn_shared_file.into();
    val["snapWindow"] = settings.snap_window.into();
    val["snapWindowKey"] = settings.snap_window_key.clone().into();
    val["recordDay"] = settings.record_day.into();
    val["inboxSources"] = settings.inbox_sources.to_json();
    val["factoryTools"] = settings.factory_tools.to_json();
    val["appTools"] = settings.app_tools.to_json();
    val["tellEarly"] = settings.tell_early.to_json();
    val["newsShow"] = settings.news.show.id().into();
    val["newsWhere"] = settings.news.place.id().into();
    val["workshopView"] = settings.workshop.view.id().into();
    val["workshopLook"] = settings.workshop.decor.id().into();
    val["workshopScenery"] = settings.workshop.scenery.id().into();
    val["workshopLight"] = settings.workshop.light.id().into();
    val["limitSwitch"] = settings.limit_switch.to_json();
    val["turnChecks"] = turn_checks_json(&settings.turn_checks);
    val["conversationAccounts"] = json!(settings.conversation_accounts);
    val["triedProjects"] = settings.tried_projects.iter().cloned().collect();
    if let Some(object) = val.as_object_mut() {
        settings.sidebar.write(object);
        crate::whats_new::write(
            settings.auto_update_check,
            settings.last_seen_version.as_deref(),
            object,
        );
        if settings.update_channel == crate::update_check::Channel::Preview {
            object.insert("updateChannel".into(), "preview".into());
        } else {
            object.remove("updateChannel");
        }
        crate::appearance::write(
            settings.appearance,
            settings.warm_tone,
            settings.merged_title_bar,
            settings.rail_icons,
            object,
        );
        crate::theme::lantern::write(settings.lantern, object);
        settings.pages.write(object);
        crate::settings_terminal::write(settings.terminal_text, object);
        crate::settings_start::write(settings.full_access, &settings.presets, object);
        settings.care.write(object);
        crate::project_tasks::write(&settings.tasks, object);
        settings.automation.write(object);
        crate::sessions_prefs::write(&settings.sessions, object);
        crate::settings_more::write(&settings.more, object);
        settings.ticket_notes.write(object);
        let away = settings
            .away_card
            .as_ref()
            .map(crate::away_card::Card::to_value);
        object.insert("awayCard".into(), away.unwrap_or_default());
    }

    serde_json::to_string_pretty(&val).unwrap_or_default()
}

fn account_settings_json(settings: &dawsha_accounts::AccountSettings) -> Value {
    use dawsha_accounts::{NearLimit, OpenTabs, PickBy, WindowChoice};
    json!({
        "nearLimit": match settings.near_limit {
            NearLimit::Off => "off",
            NearLimit::Suggest => "suggest",
            NearLimit::Auto => "auto",
        },
        "threshold": settings.threshold,
        "window": match settings.window {
            WindowChoice::FiveHour => "five_hour",
            WindowChoice::SevenDay => "seven_day",
            WindowChoice::Either => "either",
        },
        "pickBy": match settings.pick_by {
            PickBy::Headroom => "headroom",
            PickBy::Order => "order",
        },
        "openTabs": match settings.open_tabs {
            OpenTabs::Ask => "ask",
            OpenTabs::Restart => "restart",
            OpenTabs::Leave => "leave",
        },
        "askOnStart": settings.ask_on_start,
        "showInTopbar": settings.show_in_topbar,
        "fetchLimits": settings.fetch_limits,
    })
}

fn turn_checks_json(
    checks: &BTreeMap<String, dawsha_turns::checks::TurnChecksConfig>,
) -> serde_json::Value {
    let entries = checks.iter().map(|(folder, config)| {
        let value = serde_json::json!({
            "commandIds": config.command_ids,
            "autoSend": config.auto_send,
        });
        (folder.clone(), value)
    });
    serde_json::Value::Object(entries.collect())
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
