//! The window's state and how messages change it. Drawing is in `view`; this module never draws,
//! so its behaviour can be tested without a window.

mod account_resume;
mod account_switch;
mod agent;
mod agent_hub;
mod agent_jobs;
mod agent_notes;
mod agent_open;
mod agent_panes;
mod agent_send;
mod agent_state;
mod agent_ui;
mod agent_update;
pub mod dock_resize;
pub(crate) use self::agent_update::request as agent_update_request;
pub use self::agent_update::AgentUpdateMsg;
mod apply;
mod ask;
pub mod automation;
pub mod away_card;
pub mod background;
mod bridge;
pub mod broadcast;
pub mod browser;
pub mod care;
pub mod carry;
pub mod carry_on;
pub mod chat;
mod chat_box;
mod chat_dock;
pub(crate) mod chat_memory;
mod chat_panes;
pub(crate) mod chat_park;
mod chat_queue;
pub(crate) mod chat_reader;
pub mod chat_select;
pub mod chat_sent;
mod chat_switch;
pub mod chat_view;
pub mod clash;
pub mod cleanup_nudge;
pub mod clips;
mod companion;
pub mod compare;
mod connected_accounts;
mod context_watch;
pub(crate) mod db;
pub mod gutters;
pub(crate) mod pip_life;
mod pip_play;
mod pip_room;
mod pip_ui;
pub mod side_chat;
pub mod tabs;
mod term_copy;
pub mod term_decode;
pub mod term_find;
mod term_keys;
pub mod term_tools;
mod zoom;
pub use db::beside_watch::{judge as db_watch_judge, Watch as DbWatch};
pub use db::{
    explorer_objects, pick_lines, AgentMsg as DbAgentMsg, CellEdit, Confirm as DbConfirm, Context,
    ContextMenu, DbMenu, DbMsg, DbOp, DbPayload, DbResult, Doc, DocError, DocKind, Grid, GridMsg,
    Mode, PickLine, PickMsg, PickRow, Question as DbQuestion, Tag, ARM_AFTER as DB_ARM_AFTER,
    CELL_TEXT_ID, COPY_FORMATS,
};
pub use db::{rows_text, Beside as DbBeside, BesideMsg, Columns, PaneTarget};
mod app_tools;
mod data_import;
pub mod day;
mod delivery;
pub mod delivery_guide;
mod delivery_review;
mod delivery_review_read;
mod dialog_keys;
pub mod drawer;
mod factory_agents;
pub mod files;
mod focus_keys;
mod folders;
mod git_inventory;
pub mod git_status;
mod home;
mod home_arrange;
mod home_cards;
pub mod html_view;
pub mod http;
mod http_editor;
pub mod http_json;
mod http_run;
pub mod http_view_data;
mod icons;
pub mod in_chat;
pub mod inventory_service;
mod item_start;
mod keys;
pub mod lantern_offer;
pub(crate) use self::keys::escape_request;
mod launch;
mod layout_snapshots;
pub mod limit_switch;
mod restore;
pub use layout_snapshots::{snapshot_name, when};
pub use restore::{
    load as load_saved_panes, Phase as RestorePhase, RestoreMsg, State as RestoreState,
};
pub mod layouts;
pub mod live_info;
mod live_tail;
mod mcp;
mod mcp_details;
mod memory;
pub mod merge_back;
mod mini_state;
mod missions;
mod missions_wizard;
mod notes_history;
pub(crate) use self::notes_history::action as notice_action;
pub mod factory;
pub mod news;
mod notify;
mod ops;
mod orch_ui;
pub mod orchestrator;
pub mod own_account;
pub mod page_bar;
pub mod pages;
pub mod palette;
pub mod pane_menu;
mod pane_menu_jobs;
mod pane_menu_sub;
mod pane_menu_transcript;
mod pane_sessions;
mod panel;
mod panes;
pub(crate) mod pip_seat;
pub(crate) use panes::rows_window;
pub mod moves;
pub mod orch_inbox;
mod paste;
mod pointer;
mod pr_actions;
mod pr_links;
mod pr_tidy;
mod pr_watch;
mod prefs;
pub mod project_care;
pub mod project_icon_dialog;
pub mod quiet;
pub mod race;
mod recordings;
mod remote;
pub mod resume_closed;
pub mod resume_picker;
pub mod silence;
mod unseen_done;
pub(crate) use remote::{remote_chat_request, remote_start, remote_start_verified};
pub use remote::{PinEmail, RemotePhase, RemoteUiMsg};
pub(crate) mod resume;
mod review_nav;
pub use resume::missing_project_notice;
pub mod highlights;
pub mod presets;
pub mod saved_prompts;
mod services_pages_ui;
mod services_ui;
pub(crate) mod services_view_ui;
mod session;
pub mod session_timeline;
pub mod settings_reset;
pub mod settings_screen;
mod settings_transfer;
pub mod settings_typed;
mod shell_history;
pub mod start_chat;
pub mod start_flow;
pub mod start_new;
pub mod start_tour;
pub use shell_history::{
    project_key as shell_history_project_key, project_key_with as shell_history_project_key_with,
};
pub mod drawing;
pub mod knowledge;
pub mod knowledge_agents;
pub mod knowledge_started;
mod leaving;
pub mod notebook;
pub mod notebook_agents;
pub mod notebook_links;
mod release;
pub mod session_tools;
pub mod sessions;
mod sessions_geometry;
pub mod shortcut_settings;
pub mod sidebar;
mod sidebar_actions;
pub(crate) mod sidebar_data;
mod sidebar_finished;
mod skills;
pub mod slow;
mod startup;
mod status;
pub mod taskbar;
mod team_board;
mod team_board_keys;
mod terminal;
pub mod title_bar;
pub mod todo_feed;
pub mod tools;
#[cfg(windows)]
mod tray;
pub mod turns;
mod update;
pub mod when_done;
mod windows;
mod work;
pub mod workshop;
pub mod workshop_helper;
pub mod workshop_plan;
pub mod workshop_slate;
mod worktree_flow;

use std::sync::Arc;

pub use self::chat::composer_id;
pub use self::chat_box::PICKER_SEARCH;
pub(crate) use self::chat_switch::{chosen as chosen_model, current as current_model};
pub use self::chat_switch::{Joining, SwitchMsg};
pub use self::home::HomeBoardMsg;
pub(crate) use self::home_cards::day_facts;
pub use self::home_cards::HomeCardMsg;
pub use self::mini_state::{
    agents as mini_agents, send_blocked as mini_send_blocked, Exchange, MiniMsg, MiniUi, StartForm,
    SENT_FOR,
};
pub(crate) use self::pip_play::may_move as pip_may_move;
pub(crate) use self::pip_room::card_spot as pip_card_spot;
pub(crate) use self::pip_ui::place as pip_place;
pub use self::pip_ui::{Drag as PipDrag, PipMsg, PipUi, FOCUS_MS as PIP_FOCUS_MS};
pub(crate) use agent::handle as agent_request;
pub use agent_hub::AgentHub;
pub use agent_jobs::step as agent_step;
pub use agent_open::Opened;
pub use agent_state::Control;
pub(crate) use agent_ui::missions_request;
pub use agent_ui::{prepare_mcp, AgentMsg};
pub use apply::apply;
pub use data_import::resume_data_import;
pub use launch::is_program;
pub use missions::DETAILS as MISSION_DETAILS;
pub use missions_wizard::{WizardMsg, BODY as MISSION_BODY};
pub use panes::confirm_name;
pub use prefs::{load_settings, load_settings_from, settings_are_locked, settings_path};
pub use recordings::write_recording_title;
pub use status::{scan_status, STATUS_SCAN_EVERY};
pub use terminal::should_notify_terminal_command;
pub use windows::show_main;

use self::apply::drain;
use self::ask::{db_error, profiler as ask_profiler};
pub(crate) use self::ask::{sessions as ask_sessions, short_name};
pub use self::ask::{AskStage, AskState, AskWait, PendingAsk};
use self::bridge::confirm_bridge;
pub use self::carry_on::CarryOnMsg;
pub use self::chat_box::{BoxKey, ComposeMsg};
pub use self::chat_dock::{look as look_at_chat_screen, DockMsg, Permit};
use self::companion::{companion_tick, pet_counted};
use self::delivery::{delivery_tick, delivery_update};
use self::dialog_keys::dialog_key;
use self::files::{files_tick, files_update};
use self::folders::{add_project, pick_folder, use_folder};
use self::home::{home_loaded, home_open, home_show, home_tick, pr_loaded};
use self::item_start::item_started;
use self::keys::{cycle, key};
use self::launch::start;
use self::mcp::{
    ask_remove as ask_remove_mcp, cancel_remove as cancel_remove_mcp, close_form,
    confirm_remove as confirm_remove_mcp, edit_loaded, form_edit, form_saved, mcp_changed,
    mcp_loaded, mcp_read, mcp_show, mcp_status_loaded, open_add, open_config, request_edit, reveal,
    revealed, save_form, toggle as toggle_mcp_switch,
};
pub use self::missions::missions_start;
use self::missions::{
    ask_action, cancel_ask, command_done, confirm_ask, diff_read, inspect_diff, merge_request,
    merged, missions_loaded, missions_read, missions_show, missions_tick, select_mission,
    select_task, set_tab,
};
pub use self::notify::done_notices;
use self::notify::{needs_scan, notify_clicks};
use self::pane_sessions::{scan_sessions, sessions_found};
use self::panel::{
    accounts_act, accounts_tick, ask_account, cancel_account, confirm_account,
    confirm_account_tabs, limit_warnings_planned, other_limits_tick, select_tab,
    toggle as toggle_panel, usage_loaded,
};
use self::panes::{ask_close, confirm_close, resize_all};

/// How many agents close together with pane `i`.
pub(crate) fn agents_of(app: &App, i: usize) -> usize {
    panes::chat_of(app, i).len()
}
use self::pointer::{hover, press, select_word, wheel};
use self::prefs::change_settings;
use self::recordings::{
    ask_delete_recording, cancel_delete_recording, confirm_delete_recording, read_recordings,
    restore_recording, set_record_sessions,
};
pub use self::resume::checked_folder;
pub use self::resume::ResumeEntry;
use self::resume::{resume, resume_checked};
use self::services_ui::{services_show, services_tick, services_update};
use self::session::{inventory_loaded, inventory_read, workers_loaded, workers_read};
use self::skills::{
    ask_remove, cancel_remove, cancel_replace, change_skill, confirm_remove, confirm_replace,
    copy_path, export_skill, export_skills, skill_changed, skills_exported, skills_loaded,
    skills_read, skills_show,
};
use self::startup::{startup_loaded, startup_read, startup_set};
use self::todo_feed::{loaded as todo_feed_loaded, tick as todo_feed_tick};
#[cfg(windows)]
use self::tray::tray_actions;
use self::update::{
    ask_go_back, ask_restart, cancel_go_back, cancel_restart, check, checked, confirm_go_back,
    confirm_restart, downloaded, first_check_at, pill_pressed,
};
use self::windows::{toggle_mini, window_event};
use self::worktree_flow::{
    branch_update, prompt_tick, setup_tick, start_in_worktree, worktree_made,
};
use crate::accounts_worker::AccountsWorker;
use crate::chat_log::LogRead;
use crate::companion::Companion;
use crate::home_data::{HomeLoad, HomeState};
use crate::http::UreqSend;
use crate::layout::{term_size, Rect};
use crate::limits_worker::OtherLimitsState;
use crate::link::Link;
use crate::mcp_form::FormEdit;
use crate::mcp_service::{EditTarget, McpSnapshot};
use crate::mini::{self, Pill};
use crate::missions_ui::gate::MissionAction;
use crate::missions_ui::tasks::ShownDiff;
use crate::missions_ui::{Engine, Loaded, MissionTab, MissionsState};
use crate::notify::NeedsWatch;
use crate::pane::{Kind, Pane};
use crate::panel::{Confirm, Panel, PanelTab};
use crate::redraw::Cause;
use crate::selection::Point;
use crate::services::{open_accounts, system_clock, AccountOp, AccountsUpdate, Locations};
use crate::services_ui::ServicesState;
use crate::settings::{Accent, Settings, Theme};
use crate::skills_service::{SkillExport, SkillOp, SkillsUpdate};
use crate::skills_view::{SkillFilter, SkillKind};
use crate::startup::StartupState;
use crate::theme::{GAP, PANE_HEADER, PANE_PAD, RAIL, SIDEBAR, TOP_BAR};
use crate::update_check::Offer;
use crate::updates::UpdateState;
use crate::usage_view::UsageView;
use dawsha_agents::scan::Agent;
use dawsha_agents::worker_logs::WorkerRow;
use dawsha_chat::commands::Command;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_mcp::McpStatusReport;
use dawsha_missions::merge::{TaskMerge, TaskRefs};
use dawsha_supervisor::pane_env::Launch;
use iced::mouse::ScrollDelta;
use iced::widget::text_editor;
use iced::{keyboard, window};
use iced::{Size, Task};
use std::collections::HashMap;
use std::path::PathBuf;

/// The programs the top bar can start: (kind, environment override, default command).
pub const LAUNCHERS: [(Kind, &str, &str); 4] = [
    (Kind::Shell, "DAWSHA_NATIVE_SHELL", ""),
    (Kind::Claude, "DAWSHA_NATIVE_CLAUDE", "claude"),
    (Kind::Codex, "DAWSHA_NATIVE_CODEX", "codex"),
    (Kind::Antigravity, "DAWSHA_NATIVE_AGY", "agy"),
];

/// Whether starting this launcher really adds the full access flag: a command put in place of the
/// agent gets none.
pub fn starts_with_full_access(access: crate::settings_start::FullAccess, index: usize) -> bool {
    LAUNCHERS.get(index).is_some_and(|(kind, var, _)| {
        access.on(*kind)
            && std::env::var(var)
                .ok()
                .is_none_or(|program| program.is_empty())
    })
}

/// Starts a launcher in the folder in use on `account`, in a new worktree when that is switched on.
pub(crate) fn start_on(
    app: &mut App,
    index: usize,
    account: crate::worktree_setup::Account,
) -> Task<Msg> {
    app.show_new = false;
    app.resume_request = app.resume_request.saturating_add(1);
    app.resume_check_request = app.resume_check_request.saturating_add(1);
    app.shell_history.request = app.shell_history.request.saturating_add(1);
    app.shell_history.open = false;
    if app.worktree_launch {
        return start_in_worktree(app, index, account);
    }
    let cwd = app.settings.folder.clone().unwrap_or_default();
    let opening = crate::worktree_setup::Opening {
        account,
        ..Default::default()
    };
    self::launch::spawn_opening(app, index, cwd, opening);
    Task::none()
}

/// Starts a launcher in the focused pane's folder when that pane works in `project`; false when it does
/// not. Native panes hold one session each, so this opens a pane there instead of a tab.
pub(crate) fn start_here(app: &mut App, index: usize, project: &str) -> bool {
    let Some(cwd) = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
    else {
        return false;
    };
    let projects = app.settings.project_folders();
    let owner = crate::agent_control::rules::project_for_folder(&projects, &cwd);
    owner.is_some_and(|owner| crate::recent::same(owner, project))
        && tabs::add_tab(app, app.focused, index)
}

/// The launchers named in `list` (comma separated: shell, claude, codex, agy), as `Start`
/// messages, for starting sessions when the window opens (`DAWSHA_NATIVE_AUTOSTART`).
/// Runs the pending autostart launchers once AUTOSTART_WAIT has passed, unless the supervisor
/// already gave the window sessions back (a reconnect), so a restart does not add more panes.
pub fn run_autostart(app: &mut App) {
    if app.pending_autostart.is_empty() || app.started.elapsed() < AUTOSTART_WAIT {
        return;
    }
    let pending = std::mem::take(&mut app.pending_autostart);
    if !app.panes.is_empty() {
        return;
    }
    for index in pending {
        start(app, index);
    }
}

/// The launcher indexes named in a DAWSHA_NATIVE_AUTOSTART list.
pub fn autostart_indexes(list: &str) -> Vec<usize> {
    autostart(list)
        .into_iter()
        .filter_map(|msg| match msg {
            Msg::Start(i) => Some(i),
            _ => None,
        })
        .collect()
}

pub fn autostart(list: &str) -> Vec<Msg> {
    list.split(',')
        .filter_map(|name| match name.trim().to_ascii_lowercase().as_str() {
            "shell" => Some(0),
            "claude" => Some(1),
            "codex" => Some(2),
            "agy" | "antigravity" => Some(3),
            _ => None,
        })
        .map(Msg::Start)
        .collect()
}

/// Applies one font choice to settings and refreshes the process-wide fonts.
pub fn apply_font_choice(
    settings: &mut Settings,
    slot: crate::ui::fonts::FontSlot,
    family: Option<String>,
) {
    match slot {
        crate::ui::fonts::FontSlot::Interface => settings.ui_font = family,
        crate::ui::fonts::FontSlot::Code => settings.code_font = family,
        crate::ui::fonts::FontSlot::Arabic => settings.arabic_font = family,
    }
    crate::ui::fonts::set_choice(crate::ui::fonts::FontChoice {
        ui: settings.ui_font.clone(),
        code: settings.code_font.clone(),
        arabic: settings.arabic_font.clone(),
    });
}

/// Resets all font choices while preserving font size and every other setting.
pub fn reset_font_choices(settings: &mut Settings) {
    settings.ui_font = None;
    settings.code_font = None;
    settings.arabic_font = None;
    crate::ui::fonts::set_choice(crate::ui::fonts::FontChoice::default());
}

/// How many saved sessions the Resume menu lists.
pub const RESUME_LIMIT: usize = 15;

/// The fewest terminal columns a grid pane gets before the grid drops a column.
pub const MIN_PANE_COLS: u16 = 50;

/// The fewest terminal rows a grid pane aims for.
pub const MIN_PANE_ROWS: u16 = 8;

/// How long after start the window waits for the supervisor's existing sessions before it runs
/// DAWSHA_NATIVE_AUTOSTART; if any session came back, the autostart list is skipped.
pub const AUTOSTART_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// How many unsendable messages are kept.
pub const UNSENT_CAP: usize = 64;

/// How panes are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// Every pane at once, in a grid.
    #[default]
    Grid,
    /// One pane fills the area; the session list switches between them.
    Focus,
    /// The chat of the active agent: its transcript and a composer; the terminals are not shown.
    Chat,
    /// The Home board: the sessions by state, today's work, usage and Pip.
    Home,
    /// The Missions list and the selected mission's board; the terminals are not shown.
    Missions,
    /// The Services layout: the folder's run commands, dev ports and packages; the terminals are not shown.
    Services,
    /// The Delivery layout: the pull requests and work items of the signed-in providers, and the worktree cleanup; the terminals are not shown.
    Delivery,
    /// The Team Board: pull requests, sprint/open work items and deployments from connected providers.
    TeamBoard,
    /// The Files layout: the project tree, the open files and find in files; the terminals are not shown.
    Files,
    /// Local developer utilities for text, encodings, time and cryptography.
    Tools,
    /// The HTTP request workspace and collection runner.
    Http,
    /// Database connections, explorer and query workspace.
    Databases,
    /// The design system's component gallery (demo and screenshot builds only).
    Gallery,
    /// The sessions as a board of cards; the terminals keep running out of sight.
    Board,
    /// One session with the Side panel beside it.
    Panel,
    /// The installed skills and agent definitions.
    Skills,
    /// The MCP servers agents can use: Dawsha's and their own.
    Mcp,
    /// Token use, cost and limits over time.
    Usage,
    /// The folders sessions run in, their tasks and their instruction files.
    Projects,
    /// The sessions that wait for the user or finished unseen.
    Inbox,
    /// What sessions waited for and what uses the processor.
    Slow,
    /// The sessions as workers in a 3D building.
    Workshop,
    /// The person's notes and tasks.
    Notes,
    /// The Orchestrator's page: the inbox, the runs as lines and last night's report.
    Orchestrator,
}

impl Layout {
    /// The layout named in `DAWSHA_NATIVE_LAYOUT` (for screenshots and demos), case ignored.
    pub fn from_name(name: &str) -> Option<Layout> {
        match name.trim().to_ascii_lowercase().as_str() {
            "grid" => Some(Layout::Grid),
            "focus" => Some(Layout::Focus),
            "chat" => Some(Layout::Chat),
            "home" => Some(Layout::Home),
            "missions" => Some(Layout::Missions),
            "services" => Some(Layout::Services),
            "delivery" => Some(Layout::Delivery),
            "board" | "team-board" => Some(Layout::TeamBoard),
            "sessions-board" => Some(Layout::Board),
            "panel" => Some(Layout::Panel),
            "files" => Some(Layout::Files),
            "tools" => Some(Layout::Tools),
            "http" => Some(Layout::Http),
            "gallery" => Some(Layout::Gallery),
            "databases" => Some(Layout::Databases),
            "skills" => Some(Layout::Skills),
            "mcp" => Some(Layout::Mcp),
            "usage" => Some(Layout::Usage),
            "projects" => Some(Layout::Projects),
            "inbox" => Some(Layout::Inbox),
            "slow" => Some(Layout::Slow),
            "workshop" => Some(Layout::Workshop),
            "orchestrator" => Some(Layout::Orchestrator),
            "notes" => Some(Layout::Notes),
            _ => None,
        }
    }
}

/// A completed shell command received from shell integration output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedCommand {
    /// Session that ran the command.
    pub session: SessionId,
    /// Exact command text sent by shell integration.
    pub command: String,
    /// Folder in which the command ran.
    pub folder: String,
    /// Exit status reported by the shell.
    pub exit_code: i32,
    /// Elapsed time reported by the shell, in milliseconds.
    pub duration_ms: u64,
}

/// The pane's cached Git lookup, with a separate not-a-repository state for the chip view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneGitStatus {
    /// Status loaded from Git.
    Ready(dawsha_git::RepoStatus),
    /// The folder is not inside a Git repository.
    NotRepository,
    /// Git could not read the repository status.
    Failed(String),
}

/// Everything the window knows.
pub struct App {
    /// Requests from the local CLI, received on the window thread.
    pub cli_receiver: Option<
        std::sync::mpsc::Receiver<(
            dawsha_cli::Request,
            std::sync::mpsc::Sender<dawsha_cli::Reply>,
        )>,
    >,
    /// Requests from the remote server, answered only on the window thread.
    pub remote_receiver: Option<std::sync::mpsc::Receiver<crate::remote::RemoteEnvelope>>,
    /// Server-side handle for the request bridge, with no shared access to `App`.
    pub remote_bridge: Option<crate::remote::RemoteBridge>,
    /// Commands for the off-thread remote server lifecycle worker.
    pub remote_command_sender:
        Option<std::sync::mpsc::Sender<crate::remote_service::RemoteCommand>>,
    /// Bounded lifecycle updates from the remote service worker.
    pub remote_status_receiver:
        Option<std::sync::mpsc::Receiver<crate::remote_service::RemoteStatus>>,
    /// Generation token that cancels DNS readiness checks when remote access is stopped.
    pub remote_cancel_generation: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    /// Whether the person has enabled remote access in Settings.
    pub remote_access_enabled: bool,
    /// Last lifecycle message shown in Settings.
    pub remote_status: String,
    /// Public tunnel origin for the current remote server session.
    pub remote_public_url: Option<String>,
    /// One-time phone pairing code held only in window memory.
    pub remote_pairing: Option<dawsha_remote::PairingCode>,
    /// Paired devices with no token material.
    pub remote_devices: Vec<dawsha_remote::Device>,
    /// Current phone permissions.
    pub remote_capabilities: dawsha_remote::Capabilities,
    /// Device awaiting confirmation before revocation.
    pub remote_remove_device: Option<dawsha_remote::Device>,
    /// Remote starts waiting for a matching supervisor snapshot.
    pub remote_pending_starts: Vec<crate::remote::PendingStart>,
    /// Phone denials waiting for the prompt to clear before sending an optional reason.
    pub remote_pending_approval_answers: Vec<crate::remote::PendingApprovalAnswer>,
    /// Bounded history of approvals answered from a phone during this window session.
    pub remote_approval_history: Vec<serde_json::Value>,
    /// Sessions started through the remote server and therefore eligible for phone stop.
    pub remote_managed_sessions: std::collections::HashSet<dawsha_core::ids::SessionId>,
    /// Phone permissions, shared with the server so that a change takes effect at once.
    pub remote_permissions: dawsha_remote::Permissions,
    /// Which appearance of each permission prompt a phone may answer.
    pub remote_approvals: dawsha_remote::approvals::Tracker,
    /// Chat messages waiting for their Enter.
    pub remote_pending_chat: Vec<crate::remote::PendingChatSend>,
    /// Sessions a phone's message was just entered in, and when to say the agent did not start.
    pub remote_prompt_watch: Vec<(SessionId, std::time::Instant)>,
    /// What paired phones did, newest first.
    pub remote_activity: Vec<crate::remote::ActivityEntry>,
    /// A permission waiting for the person to confirm it.
    pub remote_confirm_permission: Option<crate::remote_service::RemotePermission>,
    /// The last public address, to notice a new one.
    pub remote_last_url: Option<(String, i64)>,
    /// When the address last changed, in Unix milliseconds.
    pub remote_link_changed: Option<i64>,
    /// Where remote access stands.
    pub remote_phase: RemotePhase,
    /// A fresh pairing code has been asked for and not yet arrived.
    pub remote_code_asked: bool,
    /// The number of the last approval answered from a phone.
    pub remote_history_id: u64,
    /// Waiting for a yes before phones may allow edits to CI and config files.
    pub remote_confirm_config: bool,
    pub remote_email: remote::PinEmail,
    /// Installing the tunnel program.
    pub remote_install: crate::remote_install::InstallState,
    pub link: Option<Link>,
    /// The Scheduled view and the scheduled and queued starts.
    pub automation: automation::State,
    /// A short message for the status area: connection problems, settings warnings.
    pub status: String,
    pub panes: Vec<Pane>,
    /// The saved panes being brought back and written.
    pub restore: RestoreState,
    /// What a second start of Dawsha asked this window to do.
    pub handover: Option<std::sync::mpsc::Receiver<Vec<crate::single::Ask>>>,
    /// The folders the taskbar jump list was last written with; None where no jump list is kept.
    pub jump_folders: Option<Vec<String>>,
    /// Git status cached for pane folders; views only read this background result.
    pub pane_git_status: HashMap<String, PaneGitStatus>,
    /// Repository roots discovered by the pane status workers, keyed by pane folder.
    pub pane_git_roots: HashMap<String, String>,
    /// Next time pane Git status may be refreshed.
    pub pane_git_due: Option<std::time::Instant>,
    /// Whether a pane Git status worker is running.
    pub pane_git_loading: std::collections::HashSet<String>,
    pub focused: usize,
    /// The room the page has: the window without Notebook's coil or a board's frame.
    pub window: Size,
    /// What the page was last measured for: the room the coil or frame takes, and how terminals are written.
    pub(crate) paper: (
        iced::Padding,
        (bool, bool, crate::settings_terminal::RowSpace),
    ),
    /// The project or worktree chosen in Files, held while the same session stays focused.
    pub files_choice: Option<(Option<SessionId>, String)>,
    /// Last cursor position, used for window-level drag gestures.
    pub cursor_position: iced::Point,
    /// The terminal tools: history, what is open over a terminal and images.
    pub term: crate::term_state::State,
    pub settings: Settings,
    /// The section currently shown in Settings.
    pub settings_section: SettingsSection,
    pub show_settings: bool,
    /// The Settings screen's search, keyboard row and last save error.
    pub settings_screen: settings_screen::SettingsScreen,
    /// Installed font families loaded once after Settings first opens.
    pub font_families: Option<Vec<crate::font_list::FontFamily>>,
    /// Font list loading state, used by an open picker.
    pub font_families_loading: bool,
    /// Currently open font picker.
    pub font_menu: Option<crate::ui::fonts::FontSlot>,
    /// Search text shared by the open font picker.
    pub font_search: String,
    /// Whether non-monospaced families are visible in the code picker.
    pub show_all_fonts: bool,
    pub show_folders: bool,
    pub show_resume: bool,
    /// Whether the New session menu is open.
    pub show_new: bool,
    pub start: start_flow::StartState,
    /// Saved shared-task runs and the current comparison target.
    pub races: race::Races,
    /// The launcher Enter starts while the New session menu is open for the next agent.
    pub new_other: Option<usize>,
    /// The "Ask agent" question on its way to a session.
    pub ask: AskState,
    /// Whether the top bar's More menu of folded views is open.
    pub show_more: bool,
    /// The bar's pages: the open menu, and what is joining or leaving.
    pub pages_bar: page_bar::BarState,
    /// How many notes and tasks each session added since the window opened.
    pub notes_by: HashMap<dawsha_core::ids::SessionId, usize>,
    /// "Limits by agent" is open under the top bar.
    pub show_limits: bool,
    /// Whether the limits popover was opened from the sidebar's foot.
    pub limits_at_foot: bool,
    /// `dawsha update-agents`, while it looks and asks.
    pub agent_update: self::agent_update::AgentUpdate,
    /// The saved sessions for the current folder, once listed; None while loading.
    pub resumable: Option<Vec<ResumeEntry>>,
    /// Project folders whose native session directories are missing.
    pub resume_missing: Vec<String>,
    /// File stamps for the last completed Resume watcher check, keyed by project folder.
    pub resume_stamps: HashMap<String, u64>,
    /// Whether at least one background session stamp check has completed.
    pub resume_watcher_ready: bool,
    /// Project selected in the Resume picker; None shows every recent project.
    pub resume_project: Option<String>,
    /// Whether the project selector menu is open.
    /// The Resume list's selection and previews.
    pub resume_ui: resume_picker::ResumeUi,
    /// Where the session replacing a pane goes once it starts.
    resume_place: Option<resume_picker::Place>,
    /// Agent selected in the Resume picker; None shows every agent.
    pub resume_agent: Option<Agent>,
    /// Text matched against resume titles and folder paths.
    pub resume_query: String,
    /// The newest outstanding project scan, used to ignore late answers.
    pub resume_request: u64,
    /// The newest folder validation for a session selected in Resume.
    pub resume_check_request: u64,
    /// Whether the current Resume project scan is still running.
    pub resume_loading: bool,
    /// When the Resume picker last refreshed its session list.
    pub resume_loaded_at: Option<std::time::Instant>,
    /// Shell commands typed into the terminal and the open history picker state.
    pub shell_history: shell_history::ShellHistoryState,
    /// Search text in the shell history picker.
    pub shell_history_query: String,
    /// The session waiting for the user to confirm closing it.
    pub confirm_close: Option<SessionId>,
    /// Pane tabs: what is being opened, closed or offered again.
    pub tabs: tabs::TabsState,
    /// What the pointer is carrying.
    pub carry: carry::CarryState,
    /// The sessions waiting for a usage limit to reset.
    pub carry_on: carry_on::CarryOnState,
    pub awake: crate::awake::Awake,
    /// The grid's gutters.
    pub gutters: gutters::GutterState,
    /// The bridge change waiting for the user's confirmation.
    pub confirm_bridge: Option<crate::bridge::BridgeAction>,
    /// The status line command the question before installing names.
    pub bridge_previous: Option<String>,
    /// When the panes' activity was last read from their screens.
    pub last_status_scan: Option<std::time::Instant>,
    /// Launchers DAWSHA_NATIVE_AUTOSTART asked for, run once the supervisor had time to send back
    /// the sessions it already has (and skipped if it had any).
    pub pending_autostart: Vec<usize>,
    /// When the window started.
    pub started: std::time::Instant,
    /// Unix time at window startup, used to distinguish live starts from reconnect snapshots.
    pub started_unix_ms: u64,
    /// When the panes' agent sessions were last matched.
    pub last_session_scan: Option<std::time::Instant>,
    /// Whether a session match is running off the window's thread.
    pub session_scan_running: bool,
    /// Launch details of panes whose first snapshot has not arrived yet.
    launches: HashMap<SessionId, Launch>,
    /// Sessions on a Claude account of their own.
    pub own: own_account::State,
    /// Sessions waiting for the user at the last scan (shown in the tray tooltip).
    pub waiting: usize,
    /// Whether the status bridge is installed, read when Settings opens.
    pub bridge: Option<dawsha_status::BridgeStatus>,
    /// The status line's readings, and which panes show a footer.
    pub live: crate::live_info::LiveInfo,
    /// The open "Merge back" dialog.
    pub merge: Option<merge_back::MergeDialog>,
    /// "Ask two agents": its dialog, the pairs and their confirmations.
    pub compare: compare::CompareState,
    pub side_chats: side_chat::SideChats,
    /// The notice about leftover worktrees.
    pub nudge: cleanup_nudge::Nudge,
    /// The chat's reply cards and their checks.
    pub turns: crate::turns_state::Turns,
    /// The shell drawers under the panes.
    pub drawers: drawer::Drawers,
    /// The recap, plan and last-reply lines of the panes.
    pub quiet: quiet::QuietState,
    pub layout: Layout,
    /// The command palette, the shortcut sheet and the Shortcuts settings.
    pub keyboard: palette::CommandsState,
    /// The index behind the search in every chat.
    pub chat_search: crate::chat_search::ChatSearch,
    /// The What is slow page.
    pub slow: slow::SlowState,
    /// The Workshop page.
    pub workshop: workshop::WorkshopState,
    /// What the card of the helper on screen reads from its log.
    pub helper_log: workshop_helper::HelperLog,
    /// The project sidebar's filter, menus and folder checks.
    pub sidebar: sidebar::SidebarState,
    pub pane_menu: pane_menu::PaneMenu,
    /// The Sessions layouts: the board, the Side panel and the View menu's popups.
    pub sessions: sessions::SessionsState,
    /// Layout snapshots and the dialogs of named layouts.
    pub layouts: self::layouts::LayoutsState,
    /// State for the local developer tools workspace.
    pub tools: tools::ToolsState,
    pub clips: clips::ClipsState,
    pub notes: clips::NotesState,
    /// State for the Databases workspace.
    pub db: db::DbState,
    /// The database pane beside the terminals, while it is open.
    pub db_beside: Option<db::Beside>,
    /// The right side panel: its tabs and what they have loaded.
    pub panel: Panel,
    /// The active terminal recording replay, when one is open.
    pub recording_replay: Option<crate::recording_replay::Replay>,
    /// The recording id whose replay read is still current.
    pub recording_replay_request: Option<(String, u64)>,
    /// Monotonic id for replay seek work; late results are ignored.
    pub recording_seek_request: u64,
    /// Latest target owned by the active replay worker, if a seek is in flight.
    pub recording_seek_target: Option<std::sync::Arc<crate::recording_replay::ReplaySeekTarget>>,
    /// Monotonic id for recording reads, so a late read cannot replace a newer replay.
    pub recording_request: u64,
    /// The recording title currently being edited in the replay view.
    pub recording_title_draft: String,
    /// Search text for the open recording replay.
    pub replay_search_query: String,
    /// Search hits prepared when the query changes.
    pub replay_search_hits: Vec<crate::recording_replay::ReplaySearchHit>,
    /// Whether the background search of the newest text has not answered yet.
    pub replay_searching: bool,
    /// The match jumped to last.
    pub replay_search_current: Option<usize>,
    /// The newest search typed; an older answer is ignored.
    pub replay_search_request: u64,
    /// Why the last seek failed, until the next one starts.
    pub replay_seek_error: Option<String>,
    /// Pause state returned by the supervisor for live recordings.
    pub recording_paused: HashMap<SessionId, bool>,
    /// Monotonic id for title writes, so an older write result cannot replace newer state.
    pub recording_title_request: u64,
    /// Monotonic id for recording statistics reads.
    pub recording_stats_request: u64,
    /// Project instruction file status and editor in Settings.
    pub instructions: crate::instruction_files::State,
    /// Agent rules and Claude feature switches in Settings.
    pub agent_settings: crate::agent_settings::State,
    /// Installed agent versions and the last update check in Settings.
    pub agent_versions: crate::agent_versions::State,
    /// Where the side panel's data lives.
    pub locations: Locations,
    /// The accounts worker: the one thread that runs every account read and change, in order.
    pub accounts: AccountsWorker,
    /// The Codex and Antigravity limit readings, read once a minute on a background thread.
    pub other_limits: OtherLimitsState,
    /// The native preview's update state: whether one is ready, downloading or failed.
    pub update: UpdateState,
    /// The downloaded installer, once its checksum matched.
    pub update_file: Option<PathBuf>,
    /// The release whose download can be retried without checking again.
    pub update_offer: Option<Offer>,
    /// Whether the update offer's Download, release-page and Dismiss actions are open.
    pub update_offer_open: bool,
    /// The older stable version the person may go back to.
    pub update_back: Option<Offer>,
    /// The "go back" question is open.
    pub update_back_confirm: bool,
    /// The offered version is older because the person asked for it.
    pub update_going_back: bool,
    /// Whether `dawsha-native` is on PATH; `None` where it cannot be offered.
    pub cli_on_path: Option<bool>,
    /// A validated settings file waiting for Apply or Cancel.
    pub settings_import: Option<crate::settings_transfer::ImportPreview>,
    /// The import from Dawsha 1, while its dialog is open.
    pub data_import: Option<crate::data_import::Dialog>,
    /// Dawsha 1's name with its version while it is installed.
    pub old_app: Option<String>,
    /// The import list opened by itself, so leaving it goes on to the start guide.
    pub import_greets: bool,
    /// Dawsha 1's data folder; None finds it. Tests pass a temporary one.
    pub released_folder: Option<PathBuf>,
    /// When the next automatic update check is due; None while one is running or none is scheduled.
    pub update_check_at: Option<std::time::Instant>,
    /// True while the restart question for the ready update is open.
    pub update_confirm: bool,
    /// The unsaved file names waiting for a quit decision.
    pub confirm_quit: Option<Vec<String>>,
    /// Whether confirming the unsaved-file question should continue into the ready update.
    pub restart_after_quit: bool,
    commands: HashMap<SessionId, String>,
    /// Messages that had no connection to go to, newest last (at most [`UNSENT_CAP`]).
    pub unsent: Vec<Message>,
    /// Where settings are saved; `None` keeps changes in memory only.
    pub settings_file: Option<std::path::PathBuf>,
    /// The background picture drawn behind the session panes, once it has loaded.
    pub background: Option<background::LoadedBackground>,
    /// Why the saved background picture is not drawn, when its file could not be loaded.
    pub background_error: Option<String>,
    /// The number of the latest background load; an answer carrying another number is dropped.
    pub background_request: u64,
    /// The background load in flight, if any.
    pub background_load: Option<background::BackgroundLoad>,
    /// A dim or blur moved on its slider and not saved yet.
    pub background_unsaved: Option<background::Unsaved>,
    /// The Chat view: the active agent, its thread and the composer.
    pub chat: crate::chats::Chats,
    /// The models a chat can use.
    pub models: crate::model_list::ModelList,
    /// The panes' secrets and the mission tools' bridge.
    pub agents: AgentHub,
    /// The commands agents in panes are running, and what the person is asked about them.
    pub control: Control,
    /// The MCP server new agent panes are started with, once Mission access prepared it.
    pub mcp_entry: Option<crate::mcp_attach::McpEntry>,
    /// The Missions layout: the engine, the mission list and the New mission form.
    pub missions: MissionsState,
    /// What the Orchestrator's screens remember.
    pub orch: crate::orch::Screen,
    /// The Orchestrator's page: its tab, its run and its pictures.
    pub factory: factory::FactoryState,
    pub limit_switch: limit_switch::State,
    /// The Orchestrator's inbox as its page draws it, and what is held besides.
    pub inbox: crate::inbox_items::InboxState,
    pub inbox_held: orch_inbox::Held,
    /// The Services layout: the folder's run commands, dev ports, resource history and packages.
    pub services: ServicesState,
    /// The Delivery layout: the last read of pull requests and work items, the merge confirm and the cleanup dialog.
    pub delivery: crate::delivery_ui::DeliveryState,
    /// The Work page: the report of what got done, its tabs and the ticket being edited.
    pub work: crate::work_ui::WorkState,
    /// The Work page's Releases tab: the project's release, its drafts and runs.
    pub releases: crate::release_ui::ReleaseState,
    /// The Team Board's provider snapshot, work item detail and stale request guards.
    pub team_board: crate::team_board_ui::TeamBoardState,
    /// Connected DevOps accounts shown in Settings.
    pub connected_accounts: crate::connected_accounts_ui::ConnectedAccountsState,
    /// The Files layout: the project tree, the open tabs, find in files and the explorer dialogs.
    pub files: crate::files_ui::FilesState,
    /// The built-in browser. One page for the window, whatever project Files shows.
    pub browser: crate::browser_ui::BrowserUiState,
    pub html: html_view::HtmlView,
    /// Starts external file actions; tests can replace this with a recording launcher.
    pub file_launcher: Arc<dyn crate::file_actions::ProgramLauncher>,
    /// Per-user local history store; tests replace it with a temp-folder store.
    pub local_history: Arc<dawsha_files::HistoryStore>,
    /// The HTTP workspace, request editor, response, and runner.
    pub http: http::HttpState,
    /// Agent requests to the HTTP workspace and their approvals.
    pub http_agents: http::agents::HttpAgents,
    /// The plan and checks servers, and the plans agents set.
    pub session_tools: session_tools::SessionTools,
    pub knowledge: knowledge::Knowledge,
    pub orchestrator: orchestrator::State,
    /// What is open on the Notes page and tab.
    pub notebook: notebook::Notebook,
    pub drawing: drawing::Drawings,
    /// Run and debug services, created the first time the Files panel starts an app.
    pub(crate) debug_runtime: Option<Arc<files::debug_runtime::DebugRuntime>>,
    /// Whether the next agent starts in a new worktree of the chosen folder.
    pub worktree_launch: bool,
    /// The pull request watch of the agent sessions: the worker, the states and the armed merges.
    pub pr_watch: crate::pr_watch_ui::PrWatchState,
    pub clash: crate::clash::Clashes,
    /// The branch picker of "In a new worktree", while it is open.
    pub branch_picker: Option<crate::worktree_picker::BranchPicker>,
    /// Setup commands running in new worktrees; each starts its agent when it succeeds.
    pub setup_runs: Vec<crate::worktree_setup::SetupRun>,
    /// The editable setup command for the selected folder in Settings.
    pub setup_command_editor: text_editor::Content,
    /// The editable `.worktreeinclude` rules for the selected folder.
    pub setup_patterns_editor: text_editor::Content,
    /// Manifest based commands offered for the selected folder.
    pub setup_commands: Vec<dawsha_workspace::DetectedCommand>,
    /// Why the folder's worktree setup could not be read, shown in Settings only.
    pub setup_note: String,
    /// The reads Settings runs beside the window.
    checks: folders::SettingsChecks,
    /// Cache of the main Git checkout for local-file setup reads and saves.
    pub setup_checkouts: dawsha_workspace::MainCheckouts,
    /// Prompts waiting for the agent of a new worktree to start.
    pub pending_prompts: Vec<self::worktree_flow::PendingPrompt>,
    /// The main window, once open.
    pub main_window: Option<window::Id>,
    /// The Mini window, while it is open.
    pub mini_window: Option<window::Id>,
    /// Session IDs hidden from Mini for this supervisor run only.
    pub mini_hidden: std::collections::HashSet<u64>,
    /// Whether the View menu is open.
    pub show_view_menu: bool,
    /// What the Usage, Projects and Inbox pages have loaded and have open.
    pub pages: pages::Pages,
    /// Whether the Mini window options menu is open.
    pub show_mini_menu: bool,
    /// Pip, the companion: its mood and motion.
    pub companion: Companion,
    /// Whether to move things less (the setting, else Windows), which keeps Pip still.
    pub reduced_motion: bool,
    /// What is still on its way out or in on screen.
    pub moves: moves::Moves,
    /// Pip's walk, note and events.
    pub pip_life: crate::pip_life::PipLife,
    /// What the companion has to tell.
    pub news: news::State,
    /// Pip in the hand, its menu, nap and introduction.
    pub pip_ui: PipUi,
    /// Set while Home draws Pip's card in view, so the floating Pip stays away.
    pub pip_seated: std::rc::Rc<std::cell::Cell<bool>>,
    /// How far up from the window's bottom the notice in its corner reached when last drawn; 0 without one.
    pub notice_reach: std::rc::Rc<std::cell::Cell<f32>>,
    /// Where the mouse is over a pane: (pane index, cell).
    /// The terminal cell under the pointer; most moves only change this and send no message.
    hover: std::cell::Cell<Option<(usize, Point)>>,
    pub(crate) dragging: bool,
    /// Whether the window has focus; a waiting session is only announced while it does not.
    pub window_focused: bool,
    /// The last focus state from the native window event, preserved across idle-away transitions.
    pub window_is_focused: bool,
    /// The taskbar button of the main window.
    pub taskbar: taskbar::TaskbarButton,
    /// The main window's own title bar.
    pub title_bar: title_bar::TitleBar,
    /// Whether a failed presence sample was already logged.
    pub presence_failure_logged: bool,
    /// The running work the leaving question says will stop.
    pub quit_stops: Vec<String>,
    /// Whether everything the leaving question lists is a file.
    pub quit_only_files: bool,
    /// Keyboard modifiers last reported by the window, used by terminal and chat file links.
    pub modifiers: keyboard::Modifiers,
    /// Number of files accepted from the current native drop gesture.
    pub dropped_file_count: usize,
    /// Paths reported by the OS for the current hover gesture.
    pub dropped_hover_paths: Vec<PathBuf>,
    /// Whether the current native gesture has already been handled as a group.
    pub drop_gesture_done: bool,
    /// Increasing id used to ignore delayed native drop work.
    pub drop_request_number: u64,
    /// Verified file-link segments keyed by project and exact row text.
    pub file_link_cache: crate::file_links::LinkSegmentCache,
    /// Rows already being checked by a background task.
    pub file_link_pending: std::collections::HashSet<(String, String)>,
    /// The last visible pane snapshot scanned for file references.
    pub file_link_pane_seq: HashMap<SessionId, (String, u64)>,
    /// When the throttled file-link scan last checked pane revisions.
    pub file_link_scan_at: Option<std::time::Instant>,
    /// Generation used to discard file-link answers made before a project watcher event.
    pub file_link_generation: u64,
    /// Rows copied for file-link analysis, used to keep idle ticks cheap.
    pub file_link_rows_copied: usize,
    /// Distinct candidate paths checked for file links.
    pub file_link_disk_checks: usize,
    /// The active chat log revision last included in file-link scans.
    pub file_link_chat_revision: HashMap<SessionId, std::time::Instant>,
    /// Increasing request number for clicked terminal and chat links.
    pub file_link_click_number: u64,
    /// Local History records waiting for ordered background persistence.
    pub local_history_queue: std::collections::VecDeque<(String, String, String)>,
    /// Whether one Local History record is currently being stored and flushed.
    pub local_history_running: bool,
    /// The record currently being persisted, retained so quit can flush it too.
    pub local_history_current: Option<(String, String, String)>,
    /// The current in-window usage warning, when one needs to be shown.
    pub limit_warning: Option<String>,
    /// The current account switch suggestion, when one needs to be shown.
    pub account_suggestion: Option<dawsha_accounts::RotationDecision>,
    /// Prevents repeating a switch suggestion for the same account, window and reset.
    pub suggestion_gate: dawsha_accounts::SuggestionGate,
    /// Whether the main window is visible rather than started hidden in the tray.
    pub window_visible: bool,
    /// Whether the main window is minimised, so nothing of it can be seen.
    pub main_minimized: bool,
    /// Which windows the last message changed.
    pub redraw: crate::redraw::Redraw,
    /// When something other than the clock last reached the window; it ticks slower after a while.
    pub stirred: std::time::Instant,
    /// The frames in a row whose budget left supervisor messages for the next one.
    pub drains_behind: u8,
    /// The panes on screen, worked out once while a view is built and empty at any other time.
    pub visible_now: std::cell::RefCell<Option<Vec<(usize, Rect)>>>,
    /// Whether the tray icon exists; without it the window is never hidden.
    pub tray_ready: bool,
    /// The highlight rule being typed and the lines its triggers have seen.
    pub highlights: highlights::State,
    pub day_play: day::DayState,
    /// Steps already reported as stuck, by session.
    todo_stalled: HashMap<SessionId, String>,
    /// The open dialog about a saved prompt.
    pub saved_dialog: Option<crate::saved_prompts::Dialog>,
    /// The open release notes; true also shows the older versions.
    pub whats_new: Option<bool>,
    /// The version the app was updated from, while the notes opened by that update show.
    pub whats_new_from: Option<String>,
    /// The open offer to try Lantern.
    pub lantern_offer: Option<lantern_offer::Offer>,
    /// The look to go back to while Lantern is being tried.
    pub lantern_before: Option<lantern_offer::Before>,
    /// The open full-access or preset dialog.
    pub preset_dialog: Option<presets::PresetDialog>,
    /// When the main window last lost focus, while catch-up is enabled.
    pub away_since: Option<std::time::Instant>,
    /// What the sessions did during this absence.
    pub away_watch: Option<crate::away_card::Watch>,
    /// When the sessions are next looked at during an absence.
    pub away_watch_at: Option<std::time::Instant>,
    /// Most recent completed shell commands, received from the supervisor.
    pub finished_commands: Vec<FinishedCommand>,
    /// Current taskbar progress reported by each terminal session.
    pub terminal_progress: HashMap<SessionId, (u8, u8)>,
    /// Which panes were waiting at the last scan, and which of their prompts were announced.
    pub needs: NeedsWatch,
    /// Active turns that may notify once they settle while unseen.
    pub done: crate::notify::DoneWatch,
    /// "When done" rules while the window runs.
    pub when_done: when_done::RuleState,
    /// Latest to-do progress read for each open agent session.
    pub todo_feed: HashMap<SessionId, dawsha_chat::todo::Progress>,
    todo_cache: HashMap<SessionId, todo_feed::CachedLog>,
    /// Latest plan lines for Mini, including completed and in-progress steps.
    pub todo_plans: HashMap<SessionId, Vec<crate::chat_log::PlanLine>>,
    /// The open Mini session, its drafts and the New session form.
    pub mini: MiniUi,
    /// Whether a to-do feed read is running off the window thread.
    pub todo_feed_running: bool,
    /// Whether the first feed read has established its baseline.
    pub todo_feed_initialized: bool,
    /// When the next to-do feed read is due.
    pub todo_feed_at: Option<std::time::Instant>,
    /// Where notification history is saved; tests can pass an isolated temporary folder.
    pub notification_folder: Option<PathBuf>,
    /// Start with Windows as Windows has it; None until it is first read.
    pub startup: Option<StartupState>,
    /// Home's recap and usage, and when they were last loaded.
    pub home: HomeState,
    /// Snapshots attached to the currently tracked Claude sessions.
    pub ops: crate::ops_feed::OpsState,
}

/// A section in the native Settings navigator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    /// Startup, closing the window and the tools Dawsha finds on this PC.
    #[default]
    General,
    /// Theme, frame, fonts, the background picture and the companion.
    Appearance,
    /// The user's own keys.
    Shortcuts,
    /// What Dawsha tells the user while sessions run.
    Notifications,
    /// How sessions open, look and close.
    Sessions,
    /// The shell and how terminal text reads.
    Terminal,
    /// Chat search, the clipboard and recordings.
    History,
    /// The installed agent tools.
    Agents,
    /// Detection rules and what agents in panes may do with Dawsha.
    AgentStatus,
    /// Saved Claude accounts and switching preferences.
    Accounts,
    /// Model Context Protocol servers.
    Mcp,
    /// Claude Code feature switches.
    ClaudeFeatures,
    /// Project instruction file controls.
    Instructions,
    /// Project and worktree setup.
    ProjectSetup,
    /// GitHub and Azure DevOps sign-ins and the projects on the Board.
    ConnectedAccounts,
    /// Agent access, history and cookies of the HTTP workspace.
    Http,
    /// Phones that may reach this computer.
    RemoteAccess,
    /// Bringing settings in and taking them out.
    Import,
    /// The version and updating it.
    Updates,
    /// Version, links and where the data lives.
    About,
}

impl SettingsSection {
    /// The groups of the Settings menu, top to bottom.
    pub const GROUPS: [(&'static str, &'static [Self]); 5] = [
        (
            "App",
            &[
                Self::General,
                Self::Appearance,
                Self::Shortcuts,
                Self::Notifications,
            ],
        ),
        ("Sessions", &[Self::Sessions, Self::Terminal, Self::History]),
        (
            "Agents",
            &[
                Self::Agents,
                Self::AgentStatus,
                Self::Accounts,
                Self::Mcp,
                Self::ClaudeFeatures,
                Self::Instructions,
            ],
        ),
        (
            "Projects",
            &[
                Self::ProjectSetup,
                Self::ConnectedAccounts,
                Self::Http,
                Self::RemoteAccess,
            ],
        ),
        ("Dawsha", &[Self::Import, Self::Updates, Self::About]),
    ];

    /// Every section in the order of [`Self::GROUPS`], which the arrow keys follow.
    pub const ALL: [Self; 20] = [
        Self::General,
        Self::Appearance,
        Self::Shortcuts,
        Self::Notifications,
        Self::Sessions,
        Self::Terminal,
        Self::History,
        Self::Agents,
        Self::AgentStatus,
        Self::Accounts,
        Self::Mcp,
        Self::ClaudeFeatures,
        Self::Instructions,
        Self::ProjectSetup,
        Self::ConnectedAccounts,
        Self::Http,
        Self::RemoteAccess,
        Self::Import,
        Self::Updates,
        Self::About,
    ];
}

/// What can happen in the window.
#[derive(Debug, Clone)]
pub enum Msg {
    Restore(RestoreMsg),
    Handover(Vec<crate::single::Ask>),
    /// Whether the main window turned out to be minimised after it lost focus.
    MainMinimized(bool),
    /// A command sent by the local CLI, with a one-shot reply channel.
    CliRequest(
        dawsha_cli::Request,
        std::sync::mpsc::Sender<dawsha_cli::Reply>,
    ),
    /// Agent control and Mission access.
    Agent(AgentMsg),
    /// The transcripts read for `sessions`, or for `resume --last` with its agent filter.
    CliSessions(
        std::sync::mpsc::Sender<dawsha_cli::Reply>,
        Option<Option<String>>,
        Vec<ResumeEntry>,
    ),
    Tick,
    /// The supervisor's messages arrived.
    Output,
    /// The Scheduled view.
    Automation(automation::AutomationMsg),
    /// Send a question to the only live agent session, or offer the sessions.
    AskAgent(String, Option<String>),
    /// Send the pending question to this session.
    AskAgentTo(SessionId),
    /// Start a session with this launcher for the pending question.
    StartAskAgent(usize),
    /// Close the session menu and drop the question.
    CancelAskAgent,
    /// The main-window pointer moved.
    CursorMoved(iced::Point),
    /// Open the selected pane's folder in Files/SCM from its branch chip.
    OpenPaneGit(usize),
    /// Git status for each folder captured by one pane poll.
    PaneGitStatusDone(String, PaneGitStatus),
    /// Git statuses for folders resolved together on the worker so one repository is read once.
    PaneGitStatusBatchDone(Vec<(String, PaneGitStatus)>),
    /// The repository baseline recorded when one session started.
    SessionBaselineDone(
        SessionId,
        u64,
        String,
        Result<dawsha_git::SessionBaseline, String>,
    ),
    Start(usize),
    /// The New session and New chat dialogs, the first run and the tour.
    StartUi(start_flow::StartMsg),
    /// Saved multi-agent task lifecycle.
    Race(race::RaceMsg),
    /// The pane header's "…" menu.
    PaneMenu(pane_menu::PaneMenuMsg),
    Pages(page_bar::PagesMsg),
    Focus(usize),
    Key(keyboard::Event),
    /// Text composed with an input method, for the terminal.
    ImeCommit(String),
    /// The command palette, the shortcut sheet and the Shortcuts settings.
    Commands(palette::CommandMsg),
    /// The What is slow page.
    Slow(slow::SlowMsg),
    /// The Workshop page.
    Workshop(workshop::WorkshopMsg),
    /// The log of the helper whose card is shown, as just read.
    HelperRead(workshop_helper::Answer),
    Paste(Option<String>),
    /// The clipboard's image, saved for a paste into a terminal.
    PastedImage(SessionId, Result<Option<std::path::PathBuf>, String>),
    /// The global window-picture shortcut was pressed.
    SnapWindow,
    /// A window picture was captured for the active message box.
    SnapCaptured(SessionId, bool, Result<std::path::PathBuf, String>),
    /// A captured chat picture passed the normal image checks.
    SnapChatImagePicked(SessionId, Result<crate::chat::ChatAttachment, String>),
    /// Windows could not register the saved window-picture shortcut.
    SnapShortcutError(String),
    /// Marks the next agent in the open New session menu, so Enter starts it.
    NewOther,
    /// A window event (moved, resized, close requested...) for the main or the Mini window.
    Window(window::Id, window::Event),
    /// Quit the app after stopping the Missions engine.
    Quit,
    /// Cancel the quit question for unsaved files.
    CancelQuit,
    /// Discard the named unsaved file changes and quit.
    ConfirmQuit,
    /// Open or close the Mini window.
    ToggleMini,
    /// Open or close the View menu.
    ToggleViewMenu,
    /// Focus this session's pane in the main window, from the Mini window's list.
    MiniFocus(usize),
    /// Show one session's detail in Mini, or go back to the list.
    MiniSelect(Option<SessionId>),
    /// The Mini session detail and its New session form.
    Mini(MiniMsg),
    /// Edit the Mini message composer.
    MiniDraft(String),
    /// Send the Mini message to its selected agent session.
    MiniSend,
    /// Open Source Control to review the selected session's project changes.
    MiniReview(SessionId),
    /// Hide one session from the Mini list while it continues running.
    MiniHide(usize),
    /// Show all sessions hidden from the Mini list again.
    MiniUnhide,
    /// Open or close Mini window options.
    MiniToggleMenu,
    /// Fold or open the Mini session list.
    MiniToggleFold,
    /// Show one line per Mini session.
    MiniToggleCompact,
    /// Show or hide idle and ended sessions in Mini.
    MiniToggleIdle,
    /// Open the main window's new-session picker from Mini.
    MiniNew,
    /// Toggle the notification sound from Mini.
    MiniToggleSound,
    /// Pip was clicked: show the session that waits for the user.
    PetPressed,
    /// Show or hide Pip.
    SetCompanion(bool),
    /// A message of the Services layout.
    Services(crate::services_ui::Msg),
    /// The "Merge back" dialog of a session in a worktree.
    Merge(merge_back::MergeMsg),
    /// "Ask two agents" and its pairs.
    Compare(compare::CompareMsg),
    /// A question asked in a read-only copy beside one session.
    SideChat(side_chat::SideChatMsg),
    /// The leftover-worktree notice.
    Nudge(cleanup_nudge::NudgeMsg),
    /// A message of the Delivery layout and its dialogs.
    Delivery(crate::delivery_ui::DeliveryMsg),
    /// A message of the Work page.
    Work(crate::work_ui::WorkMsg),
    /// A message of the Releases tab.
    Releases(crate::release_ui::ReleaseMsg),
    /// A Team Board interaction or provider response.
    TeamBoard(crate::team_board_ui::TeamBoardMsg),
    /// A message of the Files layout.
    Files(crate::files_ui::FilesMsg),
    /// A control or an event of the built-in browser.
    Browser(crate::browser_ui::BrowserMsg),
    /// The HTML preview of Files and of an HTTP response.
    Html(html_view::HtmlMsg),
    /// Opens a verified terminal or chat file reference in the Files layout.
    FileLinkClick(String, crate::file_links::FileRef),
    /// A background file-link probe completed for one project row.
    FileLinksPaneLoaded(
        String,
        SessionId,
        u64,
        u64,
        usize,
        Vec<(String, Vec<crate::file_links::Segment>)>,
    ),
    /// A clicked file reference was rechecked off the window thread.
    FileLinkResolved(
        u64,
        String,
        crate::file_links::FileRef,
        Result<Vec<dawsha_files::ProbeEntry>, String>,
    ),
    /// A Local History record and flush completed.
    LocalHistoryFlushed(Result<(), String>),
    /// Local History finished its final flush before quit.
    QuitHistoryFlushed(Result<(), String>),
    /// Inserts one native file drop into the focused terminal or chat composer.
    DropFile(PathBuf),
    /// Inserts all paths reported for one native drop gesture.
    DropFiles(Vec<PathBuf>),
    /// A native drop was resolved off the window thread.
    DropPasted {
        /// Request number captured when the gesture started.
        number: u64,
        /// Session under the pointer when the gesture started.
        session: dawsha_core::ids::SessionId,
        /// Pane index captured when the gesture started.
        pane: usize,
        /// Whether the target was the chat composer.
        chat: bool,
        /// Quoted paths or the reason they could not be read.
        result: Result<String, String>,
    },
    /// A message from the HTTP workspace.
    Http(http::HttpMsg),
    /// The approval prompt of agent HTTP requests.
    HttpAgents(http::agents::HttpAgentMsg),
    SessionTools(session_tools::SessionToolMsg),
    Orchestrator(orchestrator::OrchestratorMsg),
    Notebook(notebook::NotebookMsg),
    Drawing(drawing::DrawingMsg),
    Knowledge(knowledge::KnowledgeMsg),
    /// A message of a pane header or the merge-when-green confirm.
    PrWatch(crate::pr_watch_ui::PrWatchMsg),
    Clash(clash::ClashMsg),
    OrchInbox(crate::inbox_items::InboxMsg),
    /// What agents added to the inbox was written.
    InboxSaved(Result<(), String>),
    /// The top bar's "In a new worktree" switch.
    ToggleWorktreeLaunch,
    /// A worktree for a launcher was made, or could not be; the folder is the one it was made in.
    WorktreeMade(
        usize,
        crate::worktree_setup::Account,
        String,
        Result<dawsha_workspace::SessionWorktree, String>,
    ),
    /// A message of the branch picker of "In a new worktree".
    BranchPicker(crate::worktree_picker::BranchMsg),
    /// A session for a work item was started, or could not be.
    ItemStarted(self::item_start::ItemStart),
    /// A connected DevOps account settings action or provider result.
    ConnectedAccounts(crate::connected_accounts_ui::ConnectedAccountsMsg),
    /// The mouse moved over a pane's text, in pixels from the text area's corner.
    Hover(usize, iced::Point),
    Press(usize),
    Release,
    DoubleClick(usize),
    Wheel(usize, ScrollDelta),
    AskClose(usize),
    CancelClose,
    ConfirmClose,
    ToggleSettings,
    /// Starts or stops the remote access server from Settings.
    SetRemoteAccess(bool),
    /// Changes the persisted automatic tunnel-reconnect preference.
    SetRemoteAutoReconnect(bool),
    /// Creates a one-time phone pairing code.
    CreateRemotePairingCode,
    /// Changes one phone permission.
    SetRemotePermission(crate::remote_service::RemotePermission, bool),
    /// Asks before removing one paired phone.
    AskRemoveRemoteDevice(String),
    /// Removes the named paired phone after confirmation.
    ConfirmRemoveRemoteDevice,
    /// Closes the paired-phone removal question.
    CancelRemoveRemoteDevice,
    /// The other actions of the Remote access page.
    Remote(RemoteUiMsg),
    /// The Settings screen's own controls.
    SettingsScreen(settings_screen::SettingsMsg),
    /// Show the folder Dawsha keeps its data in.
    OpenDataFolder,
    /// Scrolls the Settings page to this height (the demo uses it to show the font rows).
    SettingsScroll(f32),
    /// An answer of a read Settings ran beside the window.
    SettingsChecked(folders::Checked),
    /// Open or close one searchable font picker.
    FontMenu(crate::ui::fonts::FontSlot),
    /// Update the open font picker's search query.
    FontSearch(String),
    /// Show or hide non-monospaced families in the code picker.
    ShowAllFonts(bool),
    /// Save and immediately apply one selected family.
    PickFont(crate::ui::fonts::FontSlot, String),
    /// Restore all three shipped font families.
    ResetFonts,
    /// Font metadata read off the window thread.
    FontsLoaded(Vec<crate::font_list::FontFamily>),
    SetTheme(Theme),
    /// The "Try Lantern" popup and its bar.
    LanternOffer(lantern_offer::OfferMsg),
    /// Change the accent overlay immediately and save it with the settings.
    SetAccent(Accent),
    /// Open the system picker for a background image.
    PickBackground,
    /// The picker closed: the chosen file, or None when it was cancelled.
    BackgroundPicked(Option<String>),
    /// A background load finished; the number is the request that started it.
    BackgroundLoaded(u64, Result<crate::background_image::Decoded, String>),
    /// Show or hide the background picture behind the session panes.
    SetBackgroundShown(bool),
    /// The dim is dragged: the picture follows, nothing is saved yet.
    PreviewBackgroundDim(u8),
    /// The dim slider was let go: the settings file is written once.
    ReleaseBackgroundDim,
    /// The blur is dragged: nothing is decoded or saved yet.
    PreviewBackgroundBlur(u8),
    /// The blur slider was let go: saved once, and the picture is decoded again with it.
    ReleaseBackgroundBlur,
    /// Forget the background picture; its file is kept where it is.
    RemoveBackground,
    /// Open Settings at the connected accounts.
    OpenConnectedAccounts,
    /// Change the connected DevOps refresh interval.
    SetDevopsRefresh(u64),
    FontSize(f32),
    SetConfirmClose(bool),
    SetMiniOnMinimize(bool),
    SetKeepMissingFolders(bool),
    /// A change to the selected folder's multiline setup command editor.
    SetupCommandEdit(text_editor::Action),
    /// A change to the selected folder's local files include editor.
    SetupPatternsEdit(text_editor::Action),
    /// Save the selected folder's local files include patterns.
    SaveWorktreeInclude,
    /// Append a detected setup command to the editor.
    SetupCommandSuggestion(String),
    /// Save the selected folder's setup command.
    SaveSetupCommand,
    /// Retry the failed setup for this worktree.
    RetryWorktreeSetup(String),
    /// Start the agent for a worktree whose setup failed.
    StartAnywayWorktreeSetup(String),
    SetLayout(Layout),
    /// A control or editor action in the Tools workspace.
    Tools(tools::ToolsMsg),
    Term(term_tools::TermMsg),
    Clips(clips::ClipsMsg),
    Notes(clips::NotesMsg),
    SetClipboardHistory(bool),
    /// A control or worker result in the Databases workspace.
    Databases(db::DbMsg),
    /// Focus the next pane (true) or the previous one (false), wrapping around.
    Cycle(bool),
    ToggleFolders,
    /// Opens or closes the New session menu.
    ToggleNew,
    /// Opens or closes the top bar's More menu.
    ToggleMore,
    DismissStatus,
    ToggleResume,
    AskBridge(crate::bridge::BridgeAction),
    CancelBridge,
    ConfirmBridge,
    /// The saved sessions for the current folder, newest first.
    ResumeList {
        request: u64,
        entries: Vec<ResumeEntry>,
        stamps: HashMap<String, u64>,
        missing: Vec<String>,
    },
    /// A background watcher check found session file stamps without reading transcripts.
    ResumeProbed {
        request: u64,
        stamps: HashMap<String, u64>,
        missing: Vec<String>,
    },
    /// The agent session of each pane that matched in the last scan.
    PaneSessions(Vec<(SessionId, String)>),
    /// A tracked session's latest operations snapshots arrived.
    OpsRead {
        generation: u64,
        result: Result<Vec<crate::ops_feed::OpsSnapshot>, String>,
    },
    Resume(ResumeEntry),
    /// The selected Resume project's folder check completed.
    ResumeChecked {
        request: u64,
        entry: ResumeEntry,
        result: Result<String, String>,
    },
    /// Change the project's Resume filter, or show all projects.
    ResumeProject(Option<String>),
    /// Open or close the Resume project selector.
    /// Change the agent's Resume filter, or show all agents.
    ResumeAgent(Option<Agent>),
    /// Change the Resume search text.
    ResumeQuery(String),
    /// The Resume list's selection and previews.
    Picker(resume_picker::PickerMsg),
    /// Open or close the focused shell's command history.
    ToggleShellHistory,
    /// The selected project's command history finished loading.
    ShellHistoryLoaded {
        folder: String,
        request: u64,
        entries: Result<(Vec<dawsha_store::shell_history::ShellHistoryEntry>, bool), String>,
    },
    /// Saving a submitted shell command finished.
    ShellHistorySaved(Result<bool, String>),
    /// Type one saved command into the focused shell without running it.
    TypeShellHistory(String),
    /// Search the project command history.
    ShellHistorySearch(String),
    /// Open the system folder picker.
    PickFolder,
    /// The picker closed: the chosen folder, or None when cancelled.
    Picked(Option<String>),
    /// New sessions start in this folder from now on.
    UseFolder(String),
    /// Add a project to the CLI project list without changing the active session folder.
    RegisterProject {
        folder: String,
        name: Option<String>,
    },
    /// Show or hide the right side panel.
    TogglePanel,
    /// Open the Accounts panel from the optional top-bar switcher entry.
    OpenAccountSwitcher,
    /// A message of the project sidebar.
    Sidebar(sidebar::SidebarMsg),
    /// A message of layouts and snapshots.
    Layouts(self::layouts::LayoutMsg),
    /// A message of the Sessions layouts.
    Sessions(sessions::SessionsMsg),
    /// Pane tabs and the pane order.
    Tabs(tabs::TabsMsg),
    /// Dragging a pane, a tab or a project.
    Carry(carry::CarryMsg),
    CarryOn(carry_on::CarryOnMsg),
    /// The grid's gutters.
    Gutter(gutters::GutterMsg),
    /// A message of the Usage, Projects or Inbox page.
    Page(pages::PageMsg),
    /// Show this tab of the side panel.
    SelectTab(PanelTab),
    /// The usage read finished: the usage, or why it could not be read.
    UsageLoaded(Result<UsageView, String>),
    /// Choose another usage export range.
    UsageExportRange(dawsha_usage::csv::ExportRange),
    /// Choose another usage export grouping.
    UsageExportGrouping(dawsha_usage::csv::ExportGrouping),
    /// Export usage to a folder selected by the user.
    ExportUsage,
    /// The CSV export finished.
    UsageExported(Result<Option<PathBuf>, String>),
    UsageExportPicked(Option<PathBuf>),
    UsageExportReplace(bool),
    /// Reveal the CSV file exported most recently by this window.
    RevealUsageExport,
    /// The CSV export folder was opened or could not be opened.
    UsageExportRevealed(Result<(), String>),
    /// An account read or change finished.
    AccountsUpdated(u64, Result<AccountsUpdate, String>),
    /// Save the login Claude Code is using as a new account.
    /// A session's own Claude account.
    Own(own_account::OwnMsg),
    SaveAccount,
    /// Save the account rotation preferences.
    AccountSettingsChanged(dawsha_accounts::AccountSettings),
    /// Show one section of Settings.
    SettingsSectionChanged(SettingsSection),
    /// Ask before opening Claude to add another account.
    AskAddAccount(Option<String>),
    /// Begin the confirmed add-account transaction.
    ConfirmAddAccount,
    /// Start Claude Code after the confirmed add-account request succeeds.
    StartClaude,
    /// Cancel an add-account transaction and restore the previous login.
    CancelAddAccount,
    /// Start or cancel editing an account's display name.
    EditAccountLabel(Option<String>),
    /// The account display name being typed.
    AccountLabelDraft(String),
    /// Save the edited account display name.
    SaveAccountLabel,
    /// Apply a saved account metadata or order change.
    AccountAction(AccountOp),
    /// Open or close an account's rare actions menu.
    AccountMenu(Option<String>),
    /// Opens or closes "Limits by agent" under the top bar's rings.
    ToggleLimits,
    /// The same, from the sidebar's foot, so that the popover opens beside it.
    ToggleLimitsAtFoot,
    /// The question of `dawsha update-agents`.
    AgentUpdate(self::agent_update::AgentUpdateMsg),
    /// Something pressed inside that popover: it closes and the message is handled.
    FromLimits(Box<Msg>),
    /// Settings, on the Accounts page.
    ManageAccounts,
    /// Start dragging a saved account card.
    AccountDragStart(String),
    /// Point a dragged account at another card.
    AccountDragOver(String),
    /// Finish dragging and persist the new account order.
    AccountDragFinish,
    /// Let go of a dragged card outside every card: nothing moves.
    AccountDragCancel,
    /// Go back to the account in use before the last switch.
    UndoAccountSwitch,
    /// Close the sentence about the last switch.
    DismissAccountNotice,
    /// Start a restarted tab that did not start.
    RetryAccountResume,
    /// Give up on a restarted tab that did not start.
    DismissAccountResume,
    /// Ask the user to confirm switching to or removing an account.
    AskAccount(Confirm),
    CancelAccount,
    ConfirmAccount,
    /// Choose whether to resume open Claude conversations after switching accounts.
    ConfirmAccountTabs(bool),
    /// Check GitHub for a newer native preview now (the Settings button).
    CheckUpdates,
    /// The check finished: a release to download, or nothing newer, or why it failed. `manual` is a check the user asked for.
    UpdateChecked {
        manual: bool,
        result: Result<crate::update_check::Found, String>,
    },
    /// The installer was downloaded and checked, or why it was not.
    UpdateDownloaded(Result<PathBuf, String>),
    /// The update pill was pressed.
    UpdatePressed,
    /// Hide the current update notice.
    DismissUpdate,
    /// Show the update offer actions.
    ShowUpdateOffer,
    /// Download the currently offered release.
    DownloadUpdate,
    /// Choose a settings export destination.
    ExportSettings,
    /// Opens an address in Dawsha's own browser, in the Files view.
    OpenInDawsha(String),
    /// The settings export finished.
    SettingsExported(Result<Option<PathBuf>, String>),
    /// Choose and validate a settings import file.
    ImportSettings,
    /// The settings import preview is ready, cancelled or invalid.
    SettingsImported(Result<Option<Box<crate::settings_transfer::ImportPreview>>, String>),
    /// Apply the settings shown in the import preview.
    ApplySettingsImport,
    /// Picks Replace (true) or Merge for the previewed file.
    SettingsImportReplace(bool),
    /// Cancel the settings import preview.
    CancelSettingsImport,
    /// The import of everything from Dawsha 1.
    DataImport(Box<crate::data_import::ImportMsg>),
    /// Open a validated HTTP or HTTPS link in the system browser.
    OpenExternal(String),
    /// The browser request finished or failed.
    ExternalOpened(Result<(), String>),
    /// Ask the user to confirm restarting into the ready update.
    AskRestartUpdate,
    /// Ask before going back to the older stable version.
    AskGoBack,
    ConfirmGoBack,
    CancelGoBack,
    CancelRestartUpdate,
    ConfirmRestartUpdate,
    /// Show the installed skills or agents.
    SetSkillKind(SkillKind),
    /// Show only one provider's skills or agents.
    SetSkillFilter(SkillFilter),
    /// The skills search text changed.
    SearchSkills(String),
    /// Read the MCP servers of Claude Code and Codex again.
    ReadMcp,
    /// The MCP servers were read, or why they could not be.
    McpLoaded(Result<McpSnapshot, String>),
    /// Claude Code's live status for the servers was checked.
    McpStatusLoaded(McpStatusReport),
    /// Search the MCP servers by name or scope.
    SearchMcp(String),
    /// Open the Add MCP server form.
    OpenAddMcp,
    /// Open the Edit form for the listed server with this id.
    EditMcp(String),
    /// The server's definition was read for the Edit form.
    McpEditLoaded(Result<EditTarget, String>),
    /// A change in the Add or Edit form.
    McpForm(FormEdit),
    /// Close the Add or Edit form without saving.
    CloseMcpForm,
    /// Validate and save the Add or Edit form.
    SaveMcpForm,
    /// Remove the server the Edit form is for; the form closes and the question opens.
    RemoveFromMcpForm,
    /// The form's save finished.
    McpSaved(Result<McpSnapshot, String>),
    /// Switch one listed server on or off.
    ToggleMcp(String, bool),
    /// A switch, a removal or another change to the servers finished.
    McpChanged(Result<McpSnapshot, String>),
    /// Open the folder of the server's config file.
    RevealMcp(String),
    /// The opened details of a server.
    McpDetail(crate::mcp_details::McpDetail),
    /// The folder was opened, or why it could not be.
    McpRevealed(Result<(), String>),
    /// Open the server's config file.
    OpenMcpConfig(String),
    /// Opening the server's config file finished.
    McpConfigOpened(Result<(), String>),
    /// Ask the user to confirm removing a server.
    AskRemoveMcp(String),
    CancelRemoveMcp,
    ConfirmRemoveMcp,
    /// CLAUDE.md and AGENTS.md were read for the saved project folder.
    /// Project instruction-file statuses were read for this exact folder.
    InstructionsLoadedFor {
        folder: String,
        entries: Vec<(
            crate::instruction_files::FileName,
            Result<crate::instruction_files::ReadResult, String>,
        )>,
    },
    /// Open a named instruction file in the editor.
    EditInstruction(crate::instruction_files::FileName),
    /// A named instruction file was read for the requested project folder.
    InstructionOpenedFor {
        folder: String,
        name: crate::instruction_files::FileName,
        result: Result<crate::instruction_files::ReadResult, String>,
    },
    /// Open a named instruction file in its default editor.
    OpenInstruction(crate::instruction_files::FileName),
    /// The default editor was opened or could not be opened.
    InstructionOpenedExternally(Result<(), String>),
    /// Read agent rules and Claude feature switches for Settings.
    ReadAgentSettings,
    /// Agent rules and Claude feature switches were read.
    AgentSettingsLoaded(crate::agent_settings::Loaded),
    /// User rules were reloaded from disk.
    AgentRulesReloaded(crate::agent_settings::RulesReload),
    /// Open the agent rules file in its default editor.
    OpenAgentRules,
    /// The agent rules editor was opened or could not be opened.
    AgentRulesOpened(Result<(), String>),
    /// Reload agent rules from disk.
    ReloadAgentRules,
    /// Enable or disable one Claude feature switch.
    SetAgentFeature(crate::agent_settings::FeatureId, bool),
    /// Claude feature switches were saved or why they could not be saved.
    AgentFeatureUpdated(Result<Vec<crate::agent_settings::FeatureState>, String>),
    /// Check installed agent and registry versions.
    CheckAgentVersions,
    /// Bypass the version cache and check installed tools again.
    CheckAgentVersionsAgain,
    /// Agent version check finished.
    AgentVersionsLoaded(Vec<crate::agent_versions::VersionRow>),
    /// A failed attempt to open an instruction file without a selected project.
    InstructionOpenFailed(String),
    /// An instruction file editor action.
    InstructionEdit(iced::widget::text_editor::Action),
    /// Save the instruction file after checking its disk stamp.
    SaveInstruction,
    /// The exact project, file and contents submitted by a save, plus its result.
    InstructionSavedFor {
        folder: String,
        name: crate::instruction_files::FileName,
        sent: String,
        result: Result<crate::instruction_files::Stamp, crate::instruction_files::SaveError>,
    },
    /// Reload the current instruction file after an external change.
    ReloadInstruction,
    /// Ask before overwriting a changed instruction file.
    AskOverwriteInstruction,
    CancelOverwriteInstruction,
    ConfirmOverwriteInstruction,
    /// Ask before discarding unsaved instruction edits.
    AskDiscardInstruction,
    CancelDiscardInstruction,
    ConfirmDiscardInstruction,
    /// Scan the installed skills and agents again.
    ReadSkills,
    /// The scan finished: the skills and the Dawsha skill's state, or why it failed.
    SkillsLoaded(Result<SkillsUpdate, String>),
    /// Open one listed skill or agent file.
    OpenSkill(String),
    /// The skill file was opened or could not be opened.
    SkillOpened(Result<(), String>),
    /// Install or update the Dawsha skill for Claude and Codex.
    ChangeDawshaSkill(SkillOp),
    /// The Dawsha skill change finished.
    SkillChanged(SkillOp, Result<SkillsUpdate, String>),
    /// Ask the user to confirm removing the Dawsha skill.
    AskRemoveSkill,
    CancelRemoveSkill,
    ConfirmRemoveSkill,
    /// Replace the Dawsha skill files that differ.
    ConfirmReplaceSkill,
    /// Keep the files that differ.
    CancelReplaceSkill,
    /// Export one skill or agent into a folder the user picks.
    ExportSkill(String),
    /// Export the listed skills or agents into a folder the user picks.
    ExportSkills(Vec<String>),
    /// The export finished, or the picker was cancelled (None).
    SkillsExported(Result<Option<SkillExport>, String>),
    /// Copy a skill's folder path to the clipboard.
    CopySkillPath(String),
    /// The focused session's linked worker transcripts.
    WorkersLoaded {
        generation: u64,
        agent: String,
        session_id: String,
        folder: String,
        result: Result<Vec<WorkerRow>, String>,
    },
    /// The focused session's incrementally read chat inventory.
    InventoryLoaded {
        generation: u64,
        agent: String,
        session_id: String,
        folder: String,
        result: Result<crate::chat_files::InventoryRead, String>,
    },
    /// Opens or closes one worker's details.
    ToggleWorker(String),
    /// A press in the In this chat tab.
    InChat(crate::panel::InChatMsg),
    Timeline(session_timeline::TimelineMsg),
    /// The composer's text changed.
    ChatDraft(String),
    /// Something a pane's chat shows was pressed.
    FromPane(SessionId, Box<Msg>),
    /// What a pane's chat asked for came back.
    PaneChat(SessionId, Box<Msg>),
    /// Handing a chat over to another agent.
    Switch(SwitchMsg),
    /// A local model was loaded for the waiting message.
    ModelLoaded(u64, Result<u32, String>),
    /// The model list was read.
    Models(crate::model_list::Catalog),
    /// An earlier agent's part of a saved chat was read.
    ChatStretch(usize, Result<LogRead, String>),
    /// The chat's message box and its menus.
    Compose(ComposeMsg),
    /// The cards above the message box.
    Dock(DockMsg),
    /// The Chat thread scrolled to a different image window.
    ChatScrolled(f32),
    /// What the person does in the chat thread.
    ChatView(chat_view::ChatViewMsg),
    /// Open the file picker for a Chat image attachment.
    ChatPickImage,
    /// A file dropped onto the Chat window.
    ChatDropImage(std::path::PathBuf),
    /// An image was read from the system clipboard for the Chat composer.
    ChatClipboardImage(Result<Vec<std::path::PathBuf>, String>),
    /// Copy, open, save or reveal one image in the active chat transcript.
    ChatImageAction(SessionId, usize, usize, crate::chat::ChatImageAction),
    /// Open an image from the active chat message in the large view.
    ChatLightboxOpen(SessionId, usize, usize),
    /// Close the large chat image view.
    ChatLightboxClose,
    /// Move the large chat image view to another image in the same message.
    ChatLightboxStep(i8),
    /// A transcript image action finished.
    ChatImageActionDone(Result<String, String>),
    /// An image was checked for the active session, or could not be attached.
    ChatImagePicked(
        SessionId,
        u64,
        Result<Option<crate::chat::ChatAttachment>, String>,
    ),
    /// Remove one image from the Chat composer.
    ChatRemoveImage(String),
    /// Send the composer's text to the active agent.
    ChatSend,
    /// Press Enter in this agent's terminal, once the delay after the text has passed.
    ChatSubmit(SessionId),
    /// A slash command was picked from the suggestions.
    ChatPick(String),
    /// Saved prompts.
    Saved(saved_prompts::SavedMsg),
    /// Opens the release notes (with the older ones when true), or closes them.
    WhatsNew(Option<bool>),
    /// Full access and session presets.
    Preset(presets::PresetMsg),
    /// Highlight rules.
    Highlight(highlights::HighlightMsg),
    /// "The day in 30 seconds".
    Day(day::DayMsg),
    /// The active agent's log was read: its part of the chat, or why it could not be read.
    ChatRead(SessionId, Option<String>, Result<LogRead, String>),
    /// The slash commands and skills the active agent offers.
    ChatCommands(Vec<Command>),
    /// The agent taking over was read: its handover is typed in and the chat moves to it.
    ChatSwitched(SessionId, u64, Result<LogRead, String>),
    /// A long handover transcript was written, or why the switch could not finish.
    HandoverWritten(
        SessionId,
        u64,
        LogRead,
        crate::chat_handover::Handover,
        Result<std::path::PathBuf, String>,
    ),
    /// Reveal the latest handover transcript in Explorer.
    RevealHandover,
    /// The window gained (true) or lost (false) focus.
    WindowFocus(bool),
    /// A Claude or Codex limit warning arrived.
    LimitWarning(String),
    /// Limit readings were checked off the window thread.
    LimitWarningsPlanned(Option<dawsha_system::LimitWarningPlan>),
    /// Warning settings and desktop notifications were saved or delivered.
    LimitWarningsDelivered(Result<Vec<String>, String>),
    /// Dismiss the current limit warning.
    DismissLimitWarning,
    /// Migrate limit warnings previously stored by the renderer.
    MigrateLimitWarned(serde_json::Value),
    /// An account reached its configured rotation threshold.
    AccountSuggestion(dawsha_accounts::RotationDecision),
    /// Dismiss the current account suggestion.
    AccountSuggestionDismissed,
    /// Open the existing named switch confirmation for the suggested account.
    UseSuggestedAccount,
    /// The main window was shown or hidden.
    WindowVisible(bool),
    /// Five-second system presence observation used by catch-up.
    AwayPoll(dawsha_system::away::AwayFacts),
    /// A system presence observation could not be read.
    AwayPollError(String),
    /// The main window's own title bar: its buttons and the places it is moved by.
    Title(title_bar::TitleMsg),
    /// Tries a failed taskbar update again.
    TaskbarPoll,
    /// A taskbar update failed.
    TaskbarUpdated(Result<(), String>),
    /// Notices were written to the history and shown, or why they were not.
    Notified(Result<(), String>),
    /// A press on one of the Orchestrator's screens.
    OrchUi(crate::orch::OrchUiMsg),
    /// A press on the Orchestrator's page.
    Factory(factory::FactoryMsg),
    LimitSwitch(limit_switch::LimitSwitchMsg),
    /// To-do progress from the open agent logs.
    TodoFeedLoaded(
        Vec<(
            SessionId,
            Option<dawsha_chat::todo::Progress>,
            Vec<crate::chat_log::PlanLine>,
        )>,
    ),
    TodoFeedScanned(todo_feed::TodoFeedRead),
    /// The status line's files were read.
    MemoryRead(std::collections::HashMap<SessionId, f64>),
    LiveStatusRead(live_info::StatusRead),
    Quiet(quiet::QuietMsg),
    Drawer(drawer::DrawerMsg),
    /// A reply card, its checks or the Session tab's context actions.
    Turn(turns::TurnMsg),
    /// "When done" rules.
    WhenDone(when_done::RuleMsg),
    /// A Windows notification was opened or one of its approval buttons was pressed.
    NotifyActivated(crate::notify_toast::Activation),
    /// Show a Windows notification when a session needs the user.
    SetNotifyNeeds(bool),
    /// Warn before a Claude or Codex usage limit.
    SetWarnUsageLimits(bool),
    /// Whether session notifications play the Windows notification sound.
    SetNotificationSound(bool),
    /// Whether completed shell commands over 30 seconds show a notification.
    SetLongCommandNotifications(bool),
    /// Whether to show a catch-up card after a long absence.
    SetCatchUp(bool),
    /// A button of the "While you were away" card.
    Away(away_card::AwayMsg),
    /// Start with Windows was read or changed.
    StartupLoaded(Result<StartupState, String>),
    /// Start the native preview with Windows, or not.
    SetStartWithWindows(bool),
    /// Start the native preview with Windows hidden in the tray.
    SetStartHidden(bool),
    /// Record sessions started from now on, or stop recording.
    SetRecordSessions(bool),
    /// List the recordings again.
    ReadRecordings,
    /// Ask the user to confirm deleting one recording, named in the dialog.
    AskDeleteRecording {
        id: String,
        title: String,
    },
    CancelDeleteRecording,
    ConfirmDeleteRecording,
    /// Read one recording for replay.
    ReadRecording(String),
    /// Search the recordings picker.
    RecordingSearch(String),
    /// The requested recording cast was read or failed.
    RecordingLoaded(
        String,
        u64,
        Result<crate::recording_replay::ParsedReplay, String>,
    ),
    /// Start or pause the currently open replay.
    SetReplayPlaying(bool),
    /// Pause or resume one live recording.
    SetRecordingPaused(SessionId, bool),
    /// Seek the open replay to an absolute playback time in milliseconds.
    ReplaySeek(f64),
    /// A replay seek finished on the worker thread.
    ReplaySeeked(
        u64,
        u64,
        Result<std::sync::Arc<crate::recording_replay::Replay>, String>,
    ),
    /// Change replay speed to one of its supported multipliers.
    ReplaySpeed(u8),
    /// Toggle compression of idle time in replay.
    ReplaySkipIdle(bool),
    /// Change the recording search text.
    ReplaySearch(String),
    /// The typing has rested; search for the text of this request.
    ReplaySearchRested(u64),
    /// The matches a background search found.
    ReplaySearched(u64, Vec<crate::recording_replay::ReplaySearchHit>),
    /// Seek to a selected text match.
    ReplaySearchAt(f64),
    /// Jump to the match after the one shown last.
    ReplaySearchNext,
    /// Copy the visible replay screen text.
    CopyReplayScreen,
    /// Close the replay and return to the recordings list.
    CloseRecordingReplay,
    /// Change the title draft shown in the replay view.
    RecordingTitleInput(String),
    /// Save the title for a stopped recording.
    SaveRecordingTitle,
    /// The title sidecar write finished.
    RecordingTitleSaved(String, u64, Result<String, String>),
    /// Recording statistics finished loading.
    RecordingStatsLoaded(u64, Result<dawsha_recordings::Stats, String>),
    /// Open the recordings folder in Explorer.
    OpenRecordingsFolder,
    /// Ask before deleting every stopped recording, naming the count.
    AskDeleteAllRecordings,
    CancelDeleteAllRecordings,
    ConfirmDeleteAllRecordings,
    /// Home's data was read (or failed to read).
    HomeLoaded(Box<HomeLoad>),
    /// The pictures of projects not looked at before.
    IconsRead(std::collections::HashMap<String, Option<crate::project_picture::Picture>>),
    /// Opens the picker for one recent project's icon.
    PickProjectIcon(String),
    /// Opens the project's Home settings.
    OpenProjectSettings(String),
    /// Closes the project settings popover.
    CloseProjectSettings,
    /// Removes a picked icon so the folder's detected icon can be used again.
    UseDetectedProjectIcon(String),
    /// The chosen project icon passed validation, or the picker was cancelled.
    ProjectIconPicked {
        folder: String,
        result: Result<Option<String>, String>,
    },
    /// A session card on Home was clicked: show this pane.
    HomeOpen(usize),
    /// Read the missions again now, unless a read runs or the New mission form is open.
    MissionsRead,
    /// The missions read finished: the engine and the list, or why they could not be read.
    MissionsLoaded(Result<Loaded, String>),
    /// Show this mission on the Missions board.
    SelectMission(String),
    /// Show this task's details on the Missions board.
    SelectMissionTask(usize),
    /// The worker a task would be handed to.
    MissionNextWorker(usize),
    /// Open or close an output or a file's patch.
    MissionLog(String),
    /// Show this tab under the mission's header.
    SetMissionTab(MissionTab),
    /// Show every mission in the row above the board, or only its first two lines.
    ListAllMissions(bool),
    /// Open the New mission form.
    NewMission,
    /// Close the New mission form without saving.
    CancelNewMission,
    /// The goal editor was changed.
    MissionGoal(text_editor::Action),
    /// Open the New mission form on the selected mission to replan it.
    EditMissionPlan,
    /// Read the changes of this task's branch.
    InspectMissionDiff(usize),
    /// Ask to merge this task's branch into the project checkout.
    MergeMissionTask(usize),
    /// A task's changes were read: shown for an inspection, or the merge question is asked with them.
    MissionDiffed {
        merge: bool,
        refs: TaskRefs,
        shown: Result<ShownDiff, String>,
    },
    /// The merge finished: what it did and any note about recording it, or why it failed.
    MissionMerged(Result<(TaskMerge, Option<String>), String>),
    /// A repository of the New mission form was ticked or unticked.
    MissionFolder(String),
    /// Read the chosen repositories and draft the tasks, without saving.
    AnalyzeMission,
    /// Add a saved mission's unfinished tasks to the New mission form's text.
    LoadSavedMission(String),
    /// The repositories were read, or why they could not be.
    MissionAnalyzed(u64, Result<crate::missions_ui::wizard::Inspected, String>),
    /// One of the New mission form's own controls was used.
    Wizard(WizardMsg),
    /// Save the New mission form as a draft.
    SaveNewMission,
    /// The draft was saved (its id), or why it could not be.
    MissionSaved(Result<(Engine, String), String>),
    /// Ask the person to confirm a command on the selected mission (for a task, by its index).
    AskMission(MissionAction, usize),
    /// Dismiss the command waiting for confirmation.
    CancelMissionAsk,
    /// Run the command the person confirmed.
    ConfirmMissionAsk,
    /// The command finished, or why it did not run.
    MissionCommanded(Result<(), String>),
    /// The pull requests Home lists were read (or failed to read).
    HomePrLoaded(crate::home_pr_load::PrLoad),
    /// Customize, the day's filter and Pip's card on Home.
    HomeBoard(HomeBoardMsg),
    /// The to-do, note, focus and Pick up cards.
    HomeCard(HomeCardMsg),
    /// A button on Pip's note.
    PipNote(crate::pip_life::PipAct),
    News(news::NewsMsg),
    /// Pip was dragged, right-clicked or chosen from.
    Pip(PipMsg),
}

impl App {
    /// Returns the pane and terminal cell currently under the pointer, when known.
    pub fn hovered_cell(&self) -> Option<(usize, Point)> {
        self.hover.get()
    }

    /// Takes note of the pointer over terminal `i`; the message to send when that changes what is shown or told.
    pub fn pointer_over(&self, i: usize, at: iced::Point) -> Option<Msg> {
        pointer::noted(self, i, at).then_some(Msg::Hover(i, at))
    }

    /// Whether Run and Debug has been used, so its events need reading.
    pub fn has_debug_runtime(&self) -> bool {
        self.debug_runtime.is_some()
    }

    /// Asks for the run and debug events when the services have some.
    pub fn debug_subscription(&self) -> Option<iced::Subscription<Msg>> {
        self.has_debug_runtime()
            .then(|| files::debug_runtime::events(self.files.folder.clone()))
    }

    /// A window with these settings, connected through `link` (or showing `status` when not).
    pub fn new(link: Option<Link>, status: String, settings: Settings) -> Self {
        crate::settings_more::share_agy_path(&settings.more.agy_path);
        let reduced_motion = settings
            .more
            .reduce_motion
            .effective(dawsha_winsafe::reduced_motion());
        let db_beside = db::beside::restored(&settings);
        let saved_layout = match settings.sessions.layout {
            saved if sessions::is_sessions(saved) => saved,
            _ => Layout::Grid,
        };
        let files = crate::files_ui::FilesState {
            bottom_panel_height: settings.files_panel_height,
            bottom_panel_open: settings.files_panel_open,
            explorer_width: settings.files_explorer_width,
            inspector_width: settings.files_inspector_width,
            inspector_hidden: settings.files_inspector_hidden,
            show_ignored: settings.files_show_ignored,
            shell: crate::files_shell::ShellState {
                explorer_hidden: settings.files_explorer_hidden,
                ..Default::default()
            },
            ..crate::files_ui::FilesState::default()
        };
        let locations = Locations::from_env();
        let setup_command_editor = text_editor::Content::with_text(
            settings
                .folder
                .as_deref()
                .and_then(|folder| settings.worktree_setup.get(folder))
                .map_or("", String::as_str),
        );
        let setup_patterns_editor = text_editor::Content::new();
        let remote_capabilities = settings.remote.capabilities;
        let remote_permissions = dawsha_remote::Permissions::default();
        remote_permissions.set(remote_capabilities);
        let mut app = Self {
            cli_receiver: None,
            remote_receiver: None,
            remote_bridge: None,
            remote_command_sender: None,
            remote_status_receiver: None,
            remote_cancel_generation: None,
            remote_access_enabled: false,
            remote_status: "Remote access is off.".to_owned(),
            remote_public_url: None,
            remote_pairing: None,
            remote_devices: Vec::new(),
            remote_capabilities,
            remote_remove_device: None,
            remote_pending_starts: Vec::new(),
            remote_pending_approval_answers: Vec::new(),
            remote_approval_history: Vec::new(),
            remote_managed_sessions: std::collections::HashSet::new(),
            remote_permissions,
            remote_approvals: Default::default(),
            remote_pending_chat: Vec::new(),
            remote_prompt_watch: Vec::new(),
            remote_activity: Vec::new(),
            remote_confirm_permission: None,
            remote_last_url: None,
            remote_link_changed: None,
            remote_phase: RemotePhase::default(),
            remote_code_asked: false,
            remote_history_id: 0,
            remote_confirm_config: false,
            remote_email: Default::default(),
            remote_install: Default::default(),
            link,
            status,
            panes: Vec::new(),
            restore: Default::default(),
            handover: None,
            jump_folders: None,
            pane_git_status: HashMap::new(),
            pane_git_roots: HashMap::new(),
            pane_git_due: None,
            pane_git_loading: std::collections::HashSet::new(),
            focused: 0,
            window: Size::new(1280.0, 800.0),
            paper: Default::default(),
            files_choice: None,
            cursor_position: iced::Point::ORIGIN,
            term: Default::default(),
            settings,
            settings_section: SettingsSection::default(),
            show_settings: false,
            settings_screen: settings_screen::SettingsScreen::default(),
            font_families: None,
            font_families_loading: false,
            font_menu: None,
            font_search: String::new(),
            show_all_fonts: false,
            show_folders: false,
            show_resume: false,
            show_new: false,
            start: Default::default(),
            races: Default::default(),
            models: Default::default(),
            new_other: None,
            ask: AskState::default(),
            show_more: false,
            pages_bar: Default::default(),
            notes_by: HashMap::new(),
            show_limits: false,
            limits_at_foot: false,
            agent_update: Default::default(),
            resumable: None,
            resume_missing: Vec::new(),
            resume_stamps: HashMap::new(),
            resume_watcher_ready: false,
            resume_project: None,
            resume_ui: Default::default(),
            resume_place: None,
            resume_agent: None,
            resume_query: String::new(),
            resume_request: 0,
            resume_check_request: 0,
            resume_loading: false,
            resume_loaded_at: None,
            shell_history: shell_history::ShellHistoryState::default(),
            shell_history_query: String::new(),
            confirm_close: None,
            tabs: Default::default(),
            carry: Default::default(),
            gutters: Default::default(),
            confirm_bridge: None,
            bridge_previous: None,
            last_status_scan: None,
            pending_autostart: Vec::new(),
            started: std::time::Instant::now(),
            started_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|duration| u64::try_from(duration.as_millis()).ok())
                .unwrap_or(u64::MAX),
            last_session_scan: None,
            session_scan_running: false,
            launches: HashMap::new(),
            own: Default::default(),
            waiting: 0,
            bridge: None,
            layout: saved_layout,
            live: crate::live_info::LiveInfo::default(),
            carry_on: Default::default(),
            awake: Default::default(),
            merge: None,
            compare: compare::CompareState::default(),
            side_chats: side_chat::SideChats::default(),
            nudge: cleanup_nudge::Nudge::default(),
            turns: crate::turns_state::Turns::default(),
            drawers: Default::default(),
            quiet: Default::default(),
            keyboard: Default::default(),
            chat_search: Default::default(),
            slow: Default::default(),
            workshop: Default::default(),
            helper_log: Default::default(),
            sidebar: sidebar::SidebarState::default(),
            pane_menu: pane_menu::PaneMenu::default(),
            sessions: sessions::SessionsState::default(),
            layouts: self::layouts::LayoutsState::default(),
            tools: tools::ToolsState::default(),
            clips: clips::ClipsState::default(),
            notes: clips::NotesState::default(),
            db: db::DbState::default(),
            db_beside,
            panel: Panel::default(),
            recording_replay: None,
            recording_replay_request: None,
            recording_seek_request: 0,
            recording_seek_target: None,
            recording_request: 0,
            recording_title_draft: String::new(),
            replay_search_query: String::new(),
            replay_search_hits: Vec::new(),
            replay_searching: false,
            replay_search_current: None,
            replay_search_request: 0,
            replay_seek_error: None,
            recording_paused: HashMap::new(),
            recording_title_request: 0,
            recording_stats_request: 0,
            instructions: crate::instruction_files::State::default(),
            agent_settings: crate::agent_settings::State {
                user_data: crate::bridge::user_data_dir(),
                claude_config: crate::agent_settings::claude_config_from(
                    std::env::var_os("USERPROFILE")
                        .as_deref()
                        .map(std::path::Path::new),
                    std::env::var_os("HOME")
                        .as_deref()
                        .map(std::path::Path::new),
                    std::env::var_os("CLAUDE_CONFIG_DIR")
                        .as_deref()
                        .map(std::path::Path::new),
                    std::env::var_os("DAWSHA_CLAUDE_HOME")
                        .as_deref()
                        .map(std::path::Path::new),
                ),
                ..crate::agent_settings::State::default()
            },
            agent_versions: crate::agent_versions::State::default(),
            locations: locations.clone(),
            accounts: AccountsWorker::spawn(
                system_clock(),
                locations.accounts.clone(),
                |loc, clock| open_accounts(loc, UreqSend, clock),
            ),
            other_limits: OtherLimitsState::default(),
            update: update::initial_state(),
            update_file: None,
            update_offer: None,
            update_back: None,
            update_back_confirm: false,
            update_going_back: false,
            cli_on_path: crate::cli_path::read(),
            update_offer_open: false,
            settings_import: None,
            data_import: None,
            old_app: None,
            import_greets: false,
            released_folder: None,
            update_check_at: Some(first_check_at(std::time::Instant::now())),
            update_confirm: false,
            confirm_quit: None,
            restart_after_quit: false,
            commands: HashMap::new(),
            unsent: Vec::new(),
            automation: Default::default(),
            // Only the real app's start sets the real file (main.rs), so a test never writes it.
            settings_file: None,
            background: None,
            background_error: None,
            background_request: 0,
            background_load: None,
            background_unsaved: None,
            chat: crate::chats::Chats::default(),
            agents: AgentHub::default(),
            control: Control::default(),
            mcp_entry: None,
            missions: MissionsState::default(),
            orch: crate::orch::Screen::default(),
            factory: factory::FactoryState::default(),
            limit_switch: Default::default(),
            inbox: Default::default(),
            inbox_held: Default::default(),
            services: ServicesState::new(),
            delivery: crate::delivery_ui::DeliveryState::default(),
            work: crate::work_ui::WorkState::default(),
            releases: crate::release_ui::ReleaseState::default(),
            team_board: Default::default(),
            connected_accounts: crate::connected_accounts_ui::ConnectedAccountsState::default(),
            files,
            browser: Default::default(),
            html: Default::default(),
            file_launcher: Arc::new(crate::file_actions::SystemProgramLauncher),
            local_history: Arc::new(dawsha_files::HistoryStore::new(
                dawsha_supervisor::paths::data_dir().join("local-history"),
            )),
            http: http::HttpState::default(),
            http_agents: Default::default(),
            session_tools: Default::default(),
            knowledge: Default::default(),
            orchestrator: Default::default(),
            notebook: Default::default(),
            drawing: Default::default(),
            debug_runtime: None,
            worktree_launch: false,
            pr_watch: crate::pr_watch_ui::PrWatchState::default(),
            clash: crate::clash::Clashes::default(),
            branch_picker: None,
            setup_runs: Vec::new(),
            setup_command_editor,
            setup_patterns_editor,
            setup_commands: Vec::new(),
            setup_note: String::new(),
            checks: folders::SettingsChecks::default(),
            setup_checkouts: dawsha_workspace::MainCheckouts::new(),
            pending_prompts: Vec::new(),
            main_window: None,
            mini_window: None,
            mini_hidden: std::collections::HashSet::new(),
            show_view_menu: false,
            pages: pages::Pages::default(),
            show_mini_menu: false,
            companion: Companion::new(std::time::Instant::now()),
            reduced_motion,
            moves: Default::default(),
            pip_life: Default::default(),
            news: Default::default(),
            pip_ui: Default::default(),
            pip_seated: Default::default(),
            notice_reach: Default::default(),
            hover: std::cell::Cell::default(),
            dragging: false,
            window_focused: true,
            window_is_focused: true,
            taskbar: taskbar::TaskbarButton::default(),
            title_bar: title_bar::TitleBar::default(),
            presence_failure_logged: false,
            quit_stops: Vec::new(),
            quit_only_files: false,
            modifiers: keyboard::Modifiers::default(),
            dropped_file_count: 0,
            dropped_hover_paths: Vec::new(),
            drop_gesture_done: false,
            drop_request_number: 0,
            file_link_cache: crate::file_links::LinkSegmentCache::new(),
            file_link_pending: std::collections::HashSet::new(),
            file_link_pane_seq: HashMap::new(),
            file_link_scan_at: None,
            file_link_generation: 0,
            file_link_rows_copied: 0,
            file_link_disk_checks: 0,
            file_link_chat_revision: HashMap::new(),
            file_link_click_number: 0,
            local_history_queue: std::collections::VecDeque::new(),
            local_history_running: false,
            local_history_current: None,
            limit_warning: None,
            account_suggestion: None,
            suggestion_gate: dawsha_accounts::SuggestionGate::default(),
            window_visible: true,
            main_minimized: false,
            redraw: Default::default(),
            stirred: std::time::Instant::now(),
            drains_behind: 0,
            visible_now: Default::default(),
            tray_ready: false,
            saved_dialog: None,
            preset_dialog: None,
            whats_new: None,
            whats_new_from: None,
            lantern_offer: None,
            lantern_before: None,
            highlights: Default::default(),
            day_play: Default::default(),
            todo_stalled: Default::default(),
            away_since: None,
            away_watch: None,
            away_watch_at: None,
            finished_commands: Vec::new(),
            terminal_progress: HashMap::new(),
            needs: NeedsWatch::new(),
            done: crate::notify::DoneWatch::default(),
            when_done: when_done::RuleState::default(),
            todo_feed: HashMap::new(),
            todo_cache: HashMap::new(),
            todo_plans: HashMap::new(),
            mini: MiniUi::default(),
            todo_feed_running: false,
            todo_feed_initialized: false,
            todo_feed_at: None,
            notification_folder: None,
            startup: None,
            home: HomeState::default(),
            ops: crate::ops_feed::OpsState::default(),
        };
        app.settings.board_filters.apply(&mut app.team_board);
        crate::ui::fonts::set_choice(crate::ui::fonts::FontChoice {
            ui: app.settings.ui_font.clone(),
            code: app.settings.code_font.clone(),
            arabic: app.settings.arabic_font.clone(),
        });
        restore_recording(&mut app);
        in_chat::sync_looks(&mut app);
        app
    }

    /// Width and height of one terminal cell for the current font size.
    pub fn cell(&self) -> (f32, f32) {
        self.cell_sized(self.settings.font_size)
    }

    /// The text size of a pane: its own when it was zoomed, else the setting.
    pub fn font_of(&self, pane: &Pane) -> f32 {
        pane.mine.zoom.map_or(self.settings.font_size, f32::from)
    }

    /// The cell of a pane at its own text size.
    pub fn pane_cell(&self, pane: &Pane) -> (f32, f32) {
        self.cell_sized(self.font_of(pane))
    }

    fn cell_sized(&self, size: f32) -> (f32, f32) {
        let chosen = || {
            self.settings.code_font.as_deref().and_then(|selected| {
                self.font_families
                    .as_deref()?
                    .iter()
                    .find(|family| family.name.eq_ignore_ascii_case(selected))?
                    .advance_em
            })
        };
        let width_em = crate::ui::paper::terminal_advance()
            .or_else(chosen)
            .unwrap_or(0.6);
        (size * width_em, crate::ui::paper::terminal_row(size))
    }

    /// The width the sessions and the Side panel share.
    pub fn sessions_room(&self) -> f32 {
        self.window.width
            - self.sidebar_width()
            - self.drawer_span()
            - self.db_pane_span()
            - 2.0 * GAP
    }

    /// The area the pane grid fills, inside the window.
    pub fn grid_area(&self) -> Rect {
        let room = self.sessions_room();
        let strip = if sessions::single(self.layout) {
            sessions::STRIP
        } else {
            0.0
        };
        let row = self.db_pane_row();
        let row = if row > 0.0 { row + GAP } else { 0.0 };
        Rect {
            x: if self.db_pane_left() {
                self.db_pane_span()
            } else {
                0.0
            },
            y: strip,
            w: (room - self.beside_width(room)).max(1.0),
            h: (self.window.height - self.top_height() - 2.0 * GAP - strip - row).max(1.0),
        }
    }

    /// The height above the work: the top bar, or in the Sidebar frame the slim row that carries the layouts.
    pub fn top_height(&self) -> f32 {
        if self.settings.appearance.framed() {
            let merged = self.title_bar.merged;
            let paged = self.show_settings || self.recording_replay.is_some();
            // Beside the session tabs the frame's parts join the tab row, unless the window's buttons would then
            // stand on the head of what is at the window's end.
            if sessions::single(self.layout)
                && !self.panes.is_empty()
                && !(merged && (paged || self.end_taken()))
            {
                return 0.0;
            }
            // Other pages have the row only while it has something to show, the window's buttons included.
            let page = self.show_settings || !sessions::is_sessions(self.layout);
            if page && !merged && !crate::view::frame_row_filled(self) {
                return 0.0;
            }
            crate::theme::FRAME_BAR
        } else {
            TOP_BAR
        }
    }

    /// The width of the project sidebar: the list, or the rail when folded.
    pub fn sidebar_width(&self) -> f32 {
        if self.sidebar_folded() {
            RAIL
        } else {
            SIDEBAR
        }
    }

    /// Whether the projects list stands as its rail: the person folded it, or the terminal beside the
    /// open Side panel would be narrower than it can be read.
    pub fn sidebar_folded(&self) -> bool {
        self.settings.sidebar.collapsed || (!self.sidebar.keep_open && self.sidebar_crowds())
    }

    fn sidebar_crowds(&self) -> bool {
        const TERMINAL_MIN: f32 = 420.0;
        if !sessions::is_sessions(self.layout)
            || !(self.drawer_open() || self.layout == Layout::Panel)
        {
            return false;
        }
        // Worked out for the unfolded list, and never through its own answer.
        let columns = self.columns_at(SIDEBAR);
        let room = self.window.width - SIDEBAR - columns.panel_span - columns.db_span - 2.0 * GAP;
        room - self.beside_width_in(room, columns) < TERMINAL_MIN
    }

    /// Folds or unfolds the projects list, as the person asks; their choice wins over the narrow fold.
    pub(crate) fn toggle_sidebar(&mut self) {
        let unfold = self.sidebar_folded();
        self.sidebar.keep_open = unfold;
        change_settings(self, |s| s.sidebar.collapsed = !unfold);
    }

    /// The pane working on pull request `number` of the project in `folder`: a session in one of its worktrees, on the
    /// branch a session started from that pull request is given.
    pub fn pr_session(&self, folder: &str, number: u64) -> Option<usize> {
        let plain = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
        let worktrees = format!("{}-preset-", plain(folder));
        let branch = format!("preset/pr-{number}-");
        self.panes.iter().position(|pane| {
            let Some(launch) = pane.launch.as_ref() else {
                return false;
            };
            // A repository's status is kept under the root git reports for the folder.
            let status = self
                .pane_git_roots
                .get(&launch.cwd)
                .and_then(|root| self.pane_git_status.get(root));
            let on_branch = matches!(
                status,
                Some(PaneGitStatus::Ready(status))
                    if status.info.branch.as_deref().is_some_and(|b| b.starts_with(&branch))
            );
            on_branch && plain(&launch.cwd).starts_with(&worktrees)
        })
    }

    /// The panes on screen and where each sits: all of them in a grid, or only the focused one,
    /// filling the area, in the focus layout.
    pub fn visible(&self) -> Vec<(usize, Rect)> {
        match self.visible_now.borrow().as_ref() {
            Some(shown) => shown.clone(),
            None => self.work_out_visible(),
        }
    }

    /// Whether something is being dragged that needs every pointer move.
    pub fn drags_pointer(&self) -> bool {
        self.sessions.resize.is_some()
            || self.files.bottom_panel_drag_start.is_some()
            || self.files.column_drag_start.is_some()
            || self.files.shell.drag.is_some()
            || self.files.previews.dragging()
    }

    pub(crate) fn work_out_visible(&self) -> Vec<(usize, Rect)> {
        if self.db_pane_fills() {
            return Vec::new();
        }
        match self.layout {
            Layout::Grid => {
                let awake: Vec<usize> = (0..self.panes.len())
                    .filter(|&i| self.awake(i) && !self.panes[i].behind)
                    .collect();
                let rects = self.grid_rects(awake.len());
                let mut shown: Vec<(usize, Rect)> = awake.into_iter().zip(rects).collect();
                compare::arrange(self, &mut shown);
                shown
            }
            Layout::Board => self
                .peeked()
                .map(|i| (i, self.peek_rect()))
                .into_iter()
                .collect(),
            Layout::Chat
            | Layout::Home
            | Layout::Missions
            | Layout::Services
            | Layout::Delivery
            | Layout::TeamBoard
            | Layout::Files
            | Layout::Tools
            | Layout::Http
            | Layout::Gallery
            | Layout::Databases
            | Layout::Skills
            | Layout::Mcp
            | Layout::Usage
            | Layout::Projects
            | Layout::Inbox
            | Layout::Slow
            | Layout::Orchestrator
            | Layout::Notes => Vec::new(),
            Layout::Workshop => self
                .workshop_pane()
                .map(|i| (i, self.workshop_rect()))
                .into_iter()
                .collect(),
            Layout::Focus | Layout::Panel if self.panes.is_empty() => Vec::new(),
            Layout::Focus if self.side_pane().is_some() => self.with_side_pane(),
            Layout::Focus | Layout::Panel => {
                let shown = self.focused.min(self.panes.len() - 1);
                self.awake(shown)
                    .then_some((shown, self.grid_area()))
                    .into_iter()
                    .collect()
            }
        }
    }

    /// The narrowest a grid pane may be: wide enough for MIN_PANE_COLS columns, below which
    /// shells such as PowerShell print width warnings.
    pub fn min_pane_width(&self) -> f32 {
        let (w, _) = self.cell();
        f32::from(MIN_PANE_COLS) * w + 2.0 * PANE_PAD
    }

    /// The shortest a grid pane should be: MIN_PANE_ROWS rows plus its header.
    pub fn min_pane_height(&self) -> f32 {
        let (_, h) = self.cell();
        f32::from(MIN_PANE_ROWS) * h + 2.0 * PANE_PAD + PANE_HEADER
    }

    /// Terminal columns and rows that fit a pane rectangle.
    pub fn cells_for(&self, rect: Rect) -> (u16, u16) {
        self.cells_at(self.cell(), rect)
    }

    pub(crate) fn cells_at(&self, (w, h): (f32, f32), rect: Rect) -> (u16, u16) {
        let body = Rect {
            h: (rect.h - PANE_HEADER).max(1.0),
            ..rect
        };
        let (cols, rows) = term_size(body, w, h, PANE_PAD);
        if self.settings.terminal_text.limit_line_length && sessions::single(self.layout) {
            (cols.min(crate::settings_terminal::COLUMN_CAP), rows)
        } else {
            (cols, rows)
        }
    }

    fn send(&mut self, message: Message) {
        if restore::for_placeholder(&message) || tools::cleanup::refuses(self, &message) {
            return;
        }
        // Text an agent types counts too, so a tidy-up never ends a session under a half-typed message.
        let typed = match &message {
            Message::Input { session, bytes } => Some((*session, bytes.as_slice())),
            Message::PasteText { session, text } | Message::Paste { session, text } => {
                Some((*session, text.as_bytes()))
            }
            _ => None,
        };
        if let Some((session, bytes)) = typed {
            crate::pr_watch_ui::note_input(&mut self.pr_watch.typed, session, bytes);
            self.automation.note_input(session, bytes);
            orchestrator::note_input(self, session, bytes);
            carry_on::person_typed(self, session, bytes);
        }
        if let Some(link) = self.link.as_ref() {
            if link.send(&message) {
                return;
            }
            self.link = None;
            self.agents.host.lock().panes.clear();
            drawer::lost(self);
            self.status = "Lost the connection to the session supervisor. Reopen the window to reconnect; sessions keep running.".into();
        }
        if self.unsent.len() >= UNSENT_CAP {
            self.unsent.remove(0);
        }
        self.unsent.push(message);
    }
}

/// Asks before quitting when something would be lost or stopped.
pub(super) fn request_quit(app: &mut App) -> Task<Msg> {
    app.restart_after_quit = false;
    if !leaving::must_ask_to_quit(app) {
        app.restart_after_quit = false;
        return windows::quit(app);
    }
    windows::show_main(app.main_window)
}

/// The id of the field that renames an account.
pub fn account_name_id() -> iced::widget::Id {
    iced::widget::Id::new("account-name")
}

fn is_escape(event: &keyboard::Event) -> bool {
    matches!(
        event,
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        }
    )
}

fn file_links_tick(app: &mut App) -> Task<Msg> {
    if !sessions::is_sessions(app.layout) {
        return Task::none();
    }
    let now = std::time::Instant::now();
    if app
        .file_link_scan_at
        .is_some_and(|at| now.duration_since(at) < std::time::Duration::from_millis(250))
    {
        return Task::none();
    }
    app.file_link_scan_at = Some(now);
    app.file_link_cache
        .expire(now, std::time::Duration::from_secs(60));
    let chats: Vec<SessionId> = app
        .chat
        .sessions()
        .into_iter()
        .filter(|session| app.chat_on_screen(*session))
        .collect();
    let mut work: std::collections::HashMap<SessionId, (String, u64, Vec<String>)> =
        std::collections::HashMap::new();
    let focused_only = sessions::single(app.layout);
    for (index, pane) in app.panes.iter().enumerate() {
        if focused_only && index != app.focused {
            continue;
        }
        if app.chat.shown(pane.snapshot.session) {
            continue;
        }
        let Some(launch) = pane.launch.as_ref() else {
            continue;
        };
        let session = pane.snapshot.session;
        let folder = launch.cwd.clone();
        let changed =
            app.file_link_pane_seq.get(&session) != Some(&(folder.clone(), pane.snapshot.seq));
        if !changed {
            continue;
        }
        app.file_link_pane_seq
            .insert(session, (folder.clone(), pane.snapshot.seq));
        let rows = pane
            .snapshot
            .lines
            .iter()
            .map(|line| pane.display_line(line))
            .filter(|text| crate::file_links::has_path_candidate(text))
            .chain(
                pane.links
                    .iter()
                    .filter_map(|link| crate::file_links::hyperlink_row(&link.url)),
            )
            .filter(|text| {
                !app.file_link_cache.contains(&folder, text)
                    && app.file_link_pending.insert((folder.clone(), text.clone()))
            })
            .collect::<Vec<_>>();
        app.file_link_rows_copied = app.file_link_rows_copied.saturating_add(rows.len());
        work.insert(session, (folder, pane.snapshot.seq, rows));
    }
    for session in chats {
        chat_link_rows(app, session, &mut work);
    }
    let tasks = work
        .into_iter()
        .filter(|(_, (_, _, rows))| !rows.is_empty())
        .map(|(session, (folder, seq, rows))| {
            let result_folder = folder.clone();
            let generation = app.file_link_generation;
            crate::work::perform(
                async move {
                    let (output, checks) = crate::file_links::existing_file_segments_for_rows(
                        std::path::Path::new(&folder),
                        &rows,
                    );
                    (checks, rows.into_iter().zip(output).collect::<Vec<_>>())
                },
                move |(checks, segments)| {
                    Msg::FileLinksPaneLoaded(
                        result_folder,
                        session,
                        seq,
                        generation,
                        checks,
                        segments,
                    )
                },
            )
        });
    Task::batch(tasks)
}

type LinkWork = std::collections::HashMap<SessionId, (String, u64, Vec<String>)>;

/// The file names in a chat's rows that have not been looked up, once for each read of its log.
fn chat_link_rows(app: &mut App, session: SessionId, work: &mut LinkWork) {
    let Some(revision) = app.chat.of(session).and_then(|chat| chat.loaded_at) else {
        return;
    };
    if app.file_link_chat_revision.insert(session, revision) == Some(revision) {
        return;
    }
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return;
    };
    let Some(launch) = &pane.launch else {
        return;
    };
    let item = work
        .entry(session)
        .or_insert_with(|| (launch.cwd.clone(), pane.snapshot.seq, Vec::new()));
    let rows = app.chat.of(session).map(|chat| chat.visible_rows());
    for row in rows.into_iter().flatten() {
        if crate::file_links::has_path_candidate(row.text)
            && !app.file_link_cache.contains(&item.0, row.text)
            && app
                .file_link_pending
                .insert((item.0.clone(), row.text.to_string()))
        {
            item.2.push(row.text.to_string());
        }
    }
}

/// Adds text from outside the box to the end of the draft.
fn append_draft(app: &mut App, text: &str) {
    let draft = format!("{}{text}", app.chat.draft);
    app.chat.set_draft(&draft);
}

/// Whether `msg` comes from the clock or from a check that runs by itself, and not from anything that happened.
fn routine(msg: &Msg) -> bool {
    matches!(
        msg,
        Msg::Tick
            | Msg::HelperRead(..)
            | Msg::TaskbarPoll
            | Msg::AwayPoll(..)
            | Msg::AccountsUpdated(..)
            | Msg::LiveStatusRead(..)
            | Msg::CarryOn(carry_on::CarryOnMsg::Read(..))
            | Msg::MemoryRead(..)
            | Msg::Slow(slow::SlowMsg::Looked(..))
            | Msg::OpsRead { .. }
            | Msg::PaneGitStatusBatchDone(..)
            | Msg::PaneSessions(..)
            | Msg::PrWatch(crate::pr_watch_ui::PrWatchMsg::Due)
            | Msg::Sidebar(sidebar::SidebarMsg::Checked(..))
            | Msg::TodoFeedScanned(..)
    )
}

/// What brought `msg`, which decides the windows it repaints.
fn cause_of(msg: &Msg) -> Cause {
    match msg {
        Msg::Output => Cause::Output,
        Msg::Tick | Msg::TaskbarPoll | Msg::AwayPoll(..) => Cause::Clock,
        // Links are underlined only under the pointer, so they can wait for the clock.
        Msg::FileLinksPaneLoaded(..) => Cause::Report,
        // It marks the window itself, and only when the lines changed.
        Msg::HelperRead(..) => Cause::Quiet,
        msg if routine(msg) => Cause::Report,
        Msg::PaneChat(_, inner) => cause_of(inner),
        Msg::ChatRead(..)
        | Msg::Files(
            crate::files_ui::FilesMsg::DebugPoll | crate::files_ui::FilesMsg::DebugEvents(..),
        ) => Cause::Quiet,
        _ => Cause::Person,
    }
}

/// Applies one message and marks the windows it changed.
pub fn update(app: &mut App, msg: Msg) -> Task<Msg> {
    let cause = cause_of(&msg);
    crate::ui::paper::lay(&app.settings);
    let task = apply_message(app, msg);
    windows::bind(app);
    tools::cleanup::keep_current(app);
    crate::redraw::settle(app, cause, std::time::Instant::now());
    task
}

/// Applies one message.
fn apply_message(app: &mut App, msg: Msg) -> Task<Msg> {
    if !routine(&msg) {
        app.stirred = std::time::Instant::now();
    }
    if let Some(pointer) = crate::wake::pointer() {
        app.cursor_position = windows::on_page(app, pointer);
    }
    let (routed, msg, moved) = chat_panes::route(app, msg);
    let said = notes_history::said(app);
    let shown = moves::shown(app);
    let opened = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let task = if matches!(msg, Msg::Output) {
        let (text_only, task) = apply::drain_output(app);
        // Terminal text changes no pane, chat or layout, so nothing below has anything to do.
        if text_only {
            chat_panes::release(app, routed);
            return Task::batch([moved, task]);
        }
        task
    } else {
        handle_message(app, msg)
    };
    files::review::settle(app);
    tabs::settle(app);
    moves::settle(app, shown);
    page_bar::settle(app);
    workshop::settle(app);
    if let Some(said) = said {
        notes_history::keep(app, said);
    }
    // The HTTP page reads its workspace whichever way it was opened.
    let load = if http::follows_elsewhere(app) {
        http::update(app, http::HttpMsg::Load)
    } else {
        Task::none()
    };
    let load = Task::batch([load, http::session::follow(app)]);
    // The native page is placed from the state every message leaves behind.
    let page = if app.browser.open {
        browser::sync(app)
    } else {
        Task::none()
    };
    let preview = html_view::sync(app);
    // A session opened from the keyboard takes it, as its terminal does in Dawsha 1.
    let moved_on = opened != app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let keys = if moved_on && crate::ui::focus::navigating() {
        crate::ui::focus_nav::leave()
    } else {
        Task::none()
    };
    let pictures = icons::follow(app);
    let panel = session::follow_focus(app);
    let diagrams = notebook::diagrams::settle(app);
    let drawings = drawing::settle(app);
    let task = Task::batch([
        task,
        panel,
        load,
        taskbar::sync(app),
        title_bar::sync(app),
        page,
        preview,
        keys,
        pictures,
        diagrams,
        drawings,
    ]);
    Task::batch([moved, chat_panes::settle(app, routed, task)])
}

fn handle_message(app: &mut App, msg: Msg) -> Task<Msg> {
    match msg {
        Msg::Browser(message) => return browser::update(app, message),
        Msg::Html(message) => return html_view::update(app, message),
        Msg::Tabs(message) => return tabs::update(app, message),
        Msg::Carry(message) => return carry::update(app, message),
        Msg::CarryOn(message) => return carry_on::update(app, message),
        Msg::Gutter(message) => return gutters::update(app, message),
        Msg::AskAgent(prompt, folder) => return ask::ask(app, prompt, folder, false),
        Msg::AskAgentTo(session) => return ask::to(app, session),
        Msg::StartAskAgent(launcher) => ask::start(app, launcher),
        Msg::CancelAskAgent => ask::cancel(app),
        Msg::CliRequest(request, reply) => return crate::cli::handle(app, request, reply),
        Msg::Agent(message) => return agent_ui::agent_update(app, message),
        Msg::SessionTools(message) => return session_tools::update(app, message),
        Msg::Orchestrator(message) => return orchestrator::update(app, message),
        Msg::OrchInbox(message) => {
            let task = orch_inbox::update(app, message);
            return Task::batch([task, factory::drain(app)]);
        }
        Msg::InboxSaved(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
        Msg::Notebook(message) => return notebook::update(app, message),
        Msg::Drawing(message) => return drawing::update(app, message),
        Msg::Knowledge(message) => return knowledge::update(app, message),
        Msg::HttpAgents(message) => return http::agents::update(app, message),
        Msg::CliSessions(reply, resume, found) => {
            return crate::cli::sessions_read(app, reply, resume, found);
        }
        Msg::CursorMoved(position) => {
            let position = windows::on_page(app, position);
            sessions::resize_to(app, position.x);
            app.cursor_position = position;
            if let Some((start_y, start_height)) = app.files.bottom_panel_drag_start {
                let max = files::bottom_panel_max(app);
                app.files.bottom_panel_height =
                    (start_height + start_y - position.y).clamp(160.0, max);
            }
            if let Some((splitter, start_x, explorer, inspector)) = app.files.column_drag_start {
                let dx = position.x - start_x;
                let available = (app.window.width - 46.0 - 300.0 - 8.0).max(200.0);
                match splitter {
                    crate::files_ui::FilesSplitter::Explorer => {
                        let max = (available - inspector).clamp(200.0, 560.0);
                        app.files.explorer_width = (explorer + dx).clamp(200.0, max);
                    }
                    crate::files_ui::FilesSplitter::Inspector => {
                        let max = (available - explorer).clamp(200.0, 520.0);
                        app.files.inspector_width = (inspector - dx).clamp(200.0, max);
                    }
                }
            }
        }
        Msg::FileLinkClick(folder, file) => {
            if app.modifiers.command() {
                if files::term_paths::is_outside(&file) {
                    return files::term_paths::click(app, folder, file);
                }
                return files::open_file_link(app, folder, file);
            }
            return Task::none();
        }
        Msg::FileLinkResolved(number, folder, file, result) => {
            return files::file_link_resolved(app, number, folder, file, result);
        }
        Msg::FileLinksPaneLoaded(folder, session, seq, generation, checks, segments) => {
            let current = app.panes.iter().any(|pane| {
                pane.snapshot.session == session
                    && pane.snapshot.seq == seq
                    && pane
                        .launch
                        .as_ref()
                        .is_some_and(|launch| launch.cwd == folder)
            });
            app.file_link_disk_checks = app.file_link_disk_checks.saturating_add(checks);
            for (text, found) in segments {
                app.file_link_pending
                    .remove(&(folder.clone(), text.clone()));
                if current && generation == app.file_link_generation {
                    app.file_link_cache.insert(
                        folder.clone(),
                        text,
                        found,
                        std::time::Instant::now(),
                    );
                }
            }
            if !current {
                app.file_link_pane_seq.remove(&session);
            }
            while app.file_link_cache.len() > 20_000 {
                let Some((root, text)) = app.file_link_cache.oldest() else {
                    break;
                };
                app.file_link_cache.remove(&root, &text);
            }
        }
        Msg::LocalHistoryFlushed(result) => {
            app.local_history_running = false;
            app.local_history_current = None;
            if let Err(error) = result {
                app.files.notice = Some(format!("Local History could not be saved: {error}"));
            }
            return files::flush_local_history_next(app);
        }
        Msg::QuitHistoryFlushed(result) => {
            return windows::quit_finished(app, result);
        }
        Msg::DropFile(path) => return files::drop_files(app, vec![path]),
        Msg::DropFiles(paths) => return files::drop_files(app, paths),
        Msg::DropPasted {
            number,
            session,
            pane: _,
            chat,
            result,
        } => {
            if number != app.drop_request_number {
                return Task::none();
            }
            if chat {
                if !app.chat_shown() || app.chat.active_session() != Some(session) {
                    app.status = "The chat for this drop is no longer active.".to_string();
                    return Task::none();
                }
            } else {
                let Some(index) = app
                    .panes
                    .iter()
                    .position(|target| target.snapshot.session == session && !target.ended())
                else {
                    app.status = "The session for this drop is no longer available.".to_string();
                    return Task::none();
                };
                if app.chat_shown() {
                    app.status = "The target session is no longer visible.".to_string();
                    return Task::none();
                }
                app.focused = index;
            }
            match result {
                Ok(text) if chat => append_draft(app, &text),
                Ok(text) => paste::into(app, session, text),
                Err(error) => app.status = format!("Files could not be dropped: {error}"),
            }
        }
        Msg::PaneGitStatusDone(folder, status) => git_status::loaded(app, folder, status),
        Msg::PaneGitStatusBatchDone(statuses) => {
            for (folder, status) in statuses {
                git_status::loaded(app, folder, status);
            }
        }
        Msg::SessionBaselineDone(session, started_at, folder, result) => {
            return files::scm::session_baseline_loaded(app, session, started_at, folder, result);
        }
        Msg::OpenPaneGit(index) => {
            let Some(folder) = app
                .panes
                .get(index)
                .and_then(|pane| pane.launch.as_ref())
                .map(|launch| launch.cwd.clone())
            else {
                return Task::none();
            };
            app.focused = index;
            app.files.set_folder(Some(folder));
            app.files.mode = crate::files_ui::FilesMode::SourceControl;
            app.layout = Layout::Files;
            resize_all(app);
            return files_tick(app);
        }
        Msg::Automation(message) => return automation::update(app, message),
        Msg::Restore(message) => return restore::update(app, message),
        Msg::Handover(asks) => return windows::handover(app, asks),
        Msg::MainMinimized(minimized) => return windows::minimized(app, minimized),
        Msg::Tick => {
            notes_history::tick(app);
            race::refresh(app);
            if let Some(replay) = app.recording_replay.as_mut() {
                replay.advance(std::time::Instant::now());
            }
            let requests = app
                .cli_receiver
                .as_ref()
                .map(|receiver| receiver.try_iter().collect::<Vec<_>>())
                .unwrap_or_default();
            let mut cli_tasks = requests
                .into_iter()
                .map(|(request, reply)| crate::cli::handle(app, request, reply))
                .collect::<Vec<_>>();
            cli_tasks.push(context_watch::tick(app));
            clash::tick(app, std::time::Instant::now());
            self::remote::tick(app);
            let rules_startup =
                if app.agent_settings.rules_info.is_none() && !app.agent_settings.loading {
                    update(app, Msg::ReadAgentSettings)
                } else {
                    Task::none()
                };
            cli_tasks.push(http::agents::tick(app));
            cli_tasks.push(db::agents::tick(app));
            cli_tasks.push(knowledge::tick(app));
            cli_tasks.push(http::disk::tick(app));
            cli_tasks.push(db::beside::tick(app));
            let supervisor = drain(app);
            cli_tasks.push(restore::tick(app, std::time::Instant::now()));
            windows::refresh_jump_list(app);
            if let Some(asks) = app
                .handover
                .as_ref()
                .map(|receiver| receiver.try_iter().flatten().collect::<Vec<_>>())
                .filter(|asks| !asks.is_empty())
            {
                cli_tasks.push(Task::done(Msg::Handover(asks)));
            }
            cli_tasks.push(layout_snapshots::tick(app, std::time::Instant::now()));
            cli_tasks.push(live_info::tick(app, std::time::Instant::now()));
            cli_tasks.push(turns::tick(app));
            cli_tasks.push(notebook::tick(app, std::time::Instant::now()));
            cli_tasks.push(quiet::tick(app, std::time::Instant::now()));
            cli_tasks.push(when_done::tick(app, std::time::Instant::now()));
            run_autostart(app);
            scan_status(app);
            cli_tasks.push(carry_on::tick(app, std::time::Instant::now()));
            carry_on::keep_awake(app, std::time::Instant::now());
            windows::track_away_work(app, std::time::Instant::now());
            let alerts = needs_scan(app);
            cli_tasks.push(orch_ui::notice_questions(app));
            let clicks = notify_clicks();
            let todos = todo_feed_tick(app, std::time::Instant::now());
            companion_tick(app);
            cli_tasks.push(news::tick(app, std::time::Instant::now()));
            cli_tasks.push(workshop_helper::tick(app, std::time::Instant::now()));
            let sessions = scan_sessions(app);
            let now = std::time::Instant::now();
            let ops = ops::tick(app, now);
            if app.panel.recordings.delete_all_pending
                && app
                    .panel
                    .recordings
                    .delete_all_deadline
                    .is_some_and(|deadline| now >= deadline)
            {
                app.panel.recordings.delete_all_pending = false;
                app.panel.recordings.delete_all_expected = None;
                app.panel.recordings.delete_all_deadline = None;
                app.status = "The supervisor did not confirm the recording deletion.".into();
            }
            let resume = self::resume::refresh_due(app, now);
            let pane_git = git_status::tick(app, now);
            let chat = chat::refresh(app, now);
            let file_links = file_links_tick(app);
            cli_tasks.push(own_account::tick(app, now));
            let account_tasks = accounts_tick(app, now);
            let warning_task = other_limits_tick(app, now);
            cli_tasks.extend(account_tasks);
            cli_tasks.push(warning_task);
            let updates = update::tick(app, now);
            let home = home_tick(app);
            cli_tasks.push(home_cards::tick(app));
            cli_tasks.push(mini_state::tick(app, now));
            pip_ui::tick(app, now);
            let missions = missions_tick(app, now);
            let services = services_tick(app, now);
            let delivery = delivery_tick(app, now);
            cli_tasks.push(work::tick(app, now));
            let team_board = team_board::tick(app, now);
            let files = files_tick(app);
            let watch = pr_watch::pr_watch_tick(app);
            orch_inbox::settle(app);
            cli_tasks.push(sidebar::tick(app, now));
            gutters::tick(app, now);
            tabs::tick(app, now);
            cli_tasks.push(background::tick(app, now));
            setup_tick(app);
            compare::tick(app);
            turns::name_tried(app);
            turns::restore_mark(app);
            cli_tasks.push(cleanup_nudge::tick(app, now));
            let prompts = prompt_tick(app, now);
            let clock = chrono::Utc::now().timestamp_millis();
            cli_tasks.push(automation::tick(app, clock, now));
            cli_tasks.push(orchestrator::tick(app, now));
            cli_tasks.push(ask::tick(app, now));
            cli_tasks.push(agent_jobs::tick(app, now));
            sessions::tick(app);
            cli_tasks.push(session_timeline::tick(app, now));
            cli_tasks.push(pages::tick(app));
            cli_tasks.push(palette::chats::tick(app, now));
            cli_tasks.push(slow::tick(app, now));
            cli_tasks.push(factory::tick(app));
            cli_tasks.push(limit_switch::tick(app, now));
            let mut refreshes = Vec::new();
            if app.panel.workers_due(now) {
                refreshes.push(workers_read(app));
            }
            if app.panel.inventory_due(now) {
                refreshes.push(inventory_read(app));
            }
            let refresh = Task::batch(refreshes);
            #[cfg(windows)]
            {
                cli_tasks.extend([
                    rules_startup,
                    tray_actions(app.main_window),
                    supervisor,
                    pane_git,
                    refresh,
                    sessions,
                    ops,
                    chat,
                    home,
                    missions,
                    services,
                    delivery,
                    team_board,
                    files,
                    watch,
                    alerts,
                    clicks,
                    todos,
                    updates,
                    prompts,
                    resume,
                    file_links,
                ]);
                return Task::batch(cli_tasks);
            }
            #[cfg(not(windows))]
            {
                cli_tasks.extend([
                    supervisor,
                    pane_git,
                    refresh,
                    sessions,
                    chat,
                    alerts,
                    clicks,
                    todos,
                    updates,
                    home,
                    missions,
                    services,
                    delivery,
                    files,
                    watch,
                    prompts,
                    resume,
                    file_links,
                    rules_startup,
                    ops,
                    team_board,
                ]);
                return Task::batch(cli_tasks);
            }
        }
        Msg::Output => return drain(app),
        Msg::Services(message) => return services_update(app, message),
        Msg::Delivery(message) => return delivery_update(app, message),
        Msg::Work(message) => return work::work_update(app, message),
        Msg::Releases(message) => return release::update(app, message),
        Msg::Merge(message) => return merge_back::update(app, message),
        Msg::Compare(message) => return compare::update(app, message),
        Msg::SideChat(message) => return side_chat::update(app, message),
        Msg::Nudge(message) => return cleanup_nudge::update(app, message),
        Msg::TeamBoard(message) => return team_board::update(app, message),
        Msg::ConnectedAccounts(message) => return connected_accounts::update(app, message),
        Msg::Files(message) => return files_update(app, message),
        Msg::Http(message) => return http::update(app, message),
        Msg::PrWatch(message) => return pr_watch::pr_watch_update(app, message),
        Msg::Clash(message) => return clash::update(app, message),
        Msg::PaneSessions(found) => return sessions_found(app, found),
        Msg::OpsRead { generation, result } => return ops::loaded(app, generation, result),
        Msg::TogglePanel => {
            let task = toggle_panel(app);
            db::beside::panel_opened(app);
            return task;
        }
        Msg::OpenAccountSwitcher => return update(app, Msg::ManageAccounts),
        Msg::PaneMenu(msg) => return pane_menu::update(app, msg),
        Msg::Pages(msg) => return page_bar::apply(app, msg),
        Msg::Sidebar(message) => return sidebar::update(app, message),
        Msg::Sessions(message) => return sessions::update(app, message),
        Msg::Layouts(message) => return layouts::update(app, message),
        Msg::Page(message) => return pages::update(app, message),
        Msg::SelectTab(tab) => return select_tab(app, tab),
        Msg::UsageLoaded(result) => usage_loaded(app, result),
        Msg::HomeLoaded(load) => home_loaded(app, *load),
        Msg::IconsRead(found) => icons::read(app, found),
        Msg::PickProjectIcon(folder) => return home::pick_project_icon(app, folder),
        Msg::OpenProjectSettings(folder) => {
            if app.settings.project_folders().contains(&folder) {
                app.home.project_settings = Some(folder);
            }
        }
        Msg::CloseProjectSettings => app.home.project_settings = None,
        Msg::UseDetectedProjectIcon(folder) => home::use_detected_project_icon(app, &folder),
        Msg::ProjectIconPicked { folder, result } => {
            home::project_icon_picked(app, &folder, result)
        }
        Msg::UsageExportRange(range) => app.panel.usage.export_range = range,
        Msg::UsageExportGrouping(grouping) => app.panel.usage.export_grouping = grouping,
        Msg::ExportUsage => return self::panel::usage_export(app),
        Msg::UsageExported(result) => self::panel::usage_exported(app, result),
        Msg::UsageExportPicked(folder) => return self::panel::usage_export_picked(app, folder),
        Msg::UsageExportReplace(replace) => return self::panel::usage_export_replace(app, replace),
        Msg::RevealUsageExport => return self::panel::reveal_usage_export(app),
        Msg::UsageExportRevealed(result) => {
            if let Err(error) = result {
                app.panel.usage.error = Some(error);
            }
        }
        Msg::HomeOpen(pane) => return home_open(app, pane),
        Msg::HomePrLoaded(load) => pr_loaded(app, load),
        Msg::PipNote(act) => return pip_life::act(app, act),
        Msg::News(message) => return news::news_update(app, message),
        Msg::Pip(message) => return pip_ui::update_pip(app, message),
        Msg::HomeBoard(message) => return home::home_board_update(app, message),
        Msg::HomeCard(message) => return home_cards::update_cards(app, message),
        Msg::AccountsUpdated(request_id, result) => {
            let follow_up = self::account_switch::accounts_answer(app, request_id, result);
            if app.panel.accounts.open_login_after_add == Some(request_id) {
                app.panel.accounts.open_login_after_add = None;
                if app
                    .panel
                    .accounts
                    .view
                    .as_ref()
                    .is_some_and(|view| view.pending_add)
                {
                    return Task::batch([follow_up, Task::done(Msg::StartClaude)]);
                }
            }
            return follow_up;
        }
        Msg::Own(message) => return own_account::update(app, message),
        Msg::SaveAccount => {
            let _ = accounts_act(app, AccountOp::Save);
        }
        Msg::AccountSettingsChanged(settings) => {
            change_settings(app, |saved| saved.account_settings = settings);
        }
        Msg::SettingsSectionChanged(section) => {
            let other = app.settings_section != section;
            app.settings_section = section;
            if section == SettingsSection::RemoteAccess {
                crate::tunnel::look_for_program();
            }
            app.settings_screen.focus = None;
            app.settings_screen.error = None;
            app.settings_screen.refresh_menu = false;
            app.settings_screen.http = Default::default();
            app.font_menu = None;
            let entered = settings_screen::entered(app);
            return if other {
                Task::batch([settings_screen::to_top(), entered])
            } else {
                entered
            };
        }
        Msg::SettingsScreen(message) => return settings_screen::apply(app, message),
        Msg::OpenDataFolder => return settings_screen::open_data_folder(),
        Msg::AskAddAccount(replace_id) => {
            app.panel.accounts.account_menu = None;
            app.panel.accounts.add_replace_id = replace_id;
            app.panel.accounts.confirm_add = true;
        }
        Msg::ConfirmAddAccount => {
            app.panel.accounts.confirm_add = false;
            let replace_id = app.panel.accounts.add_replace_id.take();
            app.panel.accounts.open_login_after_add =
                accounts_act(app, AccountOp::BeginAdd(replace_id));
        }
        Msg::CancelAddAccount => {
            app.panel.accounts.open_login_after_add = None;
            let _ = accounts_act(app, AccountOp::CancelAdd);
        }
        Msg::EditAccountLabel(id) => {
            app.panel.accounts.account_menu = None;
            let editing = id.is_some();
            app.panel.accounts.editing_label = id
                .as_ref()
                .and_then(|id| {
                    app.panel
                        .accounts
                        .view
                        .as_ref()?
                        .rows
                        .iter()
                        .find(|account| &account.id == id)
                })
                .map_or_else(String::new, |account| account.label.clone());
            app.panel.accounts.editing_id = id;
            if editing {
                return iced::widget::operation::focus(account_name_id());
            }
        }
        Msg::AccountLabelDraft(label) => app.panel.accounts.editing_label = label,
        Msg::SaveAccountLabel => {
            // While another change runs the field stays open with what was typed.
            if app.panel.accounts.busy {
                return Task::none();
            }
            if let Some(id) = app.panel.accounts.editing_id.take() {
                accounts_act(
                    app,
                    AccountOp::Update {
                        id,
                        label: Some(app.panel.accounts.editing_label.trim().to_string()),
                        color: None,
                        enabled: None,
                    },
                );
            }
        }
        Msg::AccountAction(op) => {
            app.panel.accounts.account_menu = None;
            let _ = accounts_act(app, op);
        }
        Msg::AccountMenu(id) => app.panel.accounts.account_menu = id,
        Msg::AgentUpdate(message) => return self::agent_update::update(app, message),
        Msg::ToggleLimitsAtFoot => {
            let task = update(app, Msg::ToggleLimits);
            app.limits_at_foot = true;
            return task;
        }
        Msg::ToggleLimits => {
            app.limits_at_foot = false;
            app.show_limits = !app.show_limits;
            if app.show_limits {
                self::panel::accounts_read(app);
            }
        }
        Msg::FromLimits(message) => {
            app.show_limits = false;
            return update(app, *message);
        }
        Msg::ManageAccounts => {
            let opening = if app.show_settings {
                Task::none()
            } else {
                update(app, Msg::ToggleSettings)
            };
            let section = update(app, Msg::SettingsSectionChanged(SettingsSection::Accounts));
            return Task::batch([opening, section]);
        }
        Msg::AccountDragStart(id) => {
            if !app.panel.accounts.busy {
                app.panel.accounts.drag_source = Some(id.clone());
                app.panel.accounts.drag_target = Some(id);
            }
        }
        Msg::AccountDragOver(id) => {
            if app.panel.accounts.drag_source.is_some() {
                app.panel.accounts.drag_target = Some(id);
            }
        }
        Msg::AccountDragCancel => {
            app.panel.accounts.drag_source = None;
            app.panel.accounts.drag_target = None;
        }
        Msg::AccountDragFinish => {
            let source = app.panel.accounts.drag_source.take();
            let target = app.panel.accounts.drag_target.take();
            if let (Some(source), Some(target), Some(view)) =
                (source, target, app.panel.accounts.view.as_ref())
            {
                let mut ids: Vec<String> = view.rows.iter().map(|row| row.id.clone()).collect();
                if let (Some(from), Some(to)) = (
                    ids.iter().position(|id| id == &source),
                    ids.iter().position(|id| id == &target),
                ) {
                    if from != to {
                        let moved = ids.remove(from);
                        ids.insert(to, moved);
                        let _ = accounts_act(app, AccountOp::Reorder(ids));
                    }
                }
            }
        }
        Msg::AskAccount(confirm) => ask_account(app, confirm),
        Msg::CancelAccount => cancel_account(app),
        Msg::ConfirmAccount => confirm_account(app),
        Msg::ConfirmAccountTabs(restart) => confirm_account_tabs(app, restart),
        Msg::CheckUpdates => return check(app, true),
        Msg::UpdateChecked { manual, result } => return checked(app, manual, result),
        Msg::UpdateDownloaded(result) => downloaded(app, result),
        Msg::UpdatePressed => return pill_pressed(app),
        Msg::DismissUpdate => update::dismiss(app),
        Msg::ShowUpdateOffer => {
            app.update_confirm = false;
            app.update_offer_open = true;
        }
        Msg::DownloadUpdate => {
            app.update_offer_open = false;
            return update::download(app);
        }
        Msg::ExportSettings => return settings_transfer::export(app),
        Msg::OpenInDawsha(url) => {
            return Task::batch([
                update(app, Msg::SetLayout(Layout::Files)),
                update(
                    app,
                    Msg::Files(crate::files_ui::FilesMsg::BottomPanelSelect(
                        crate::files_ui::FilesBottomPanel::Browser,
                    )),
                ),
                update(
                    app,
                    Msg::Browser(crate::browser_ui::BrowserMsg::Address(url)),
                ),
                update(app, Msg::Browser(crate::browser_ui::BrowserMsg::Navigate)),
            ]);
        }
        Msg::SettingsExported(result) => match result {
            Ok(Some(path)) => app.status = format!("Settings saved to {}", path.display()),
            Ok(None) => {}
            Err(error) => app.status = error,
        },
        Msg::ImportSettings => return settings_transfer::import(app),
        Msg::SettingsImported(Ok(preview)) => {
            app.settings_import = preview.map(|preview| *preview);
        }
        Msg::SettingsImported(Err(error)) => app.status = error,
        Msg::SettingsImportReplace(on) => {
            if let Some(replacing) = app
                .settings_import
                .as_mut()
                .and_then(|p| p.replacing.as_mut())
            {
                replacing.chosen = on;
                replacing.asking = false;
            }
        }
        Msg::ApplySettingsImport => {
            if let Some(replacing) = app
                .settings_import
                .as_mut()
                .and_then(|p| p.replacing.as_mut())
            {
                if replacing.chosen && !replacing.asking {
                    replacing.asking = true;
                    return Task::none();
                }
            }
            if let Some(preview) = app.settings_import.take() {
                match crate::settings_transfer::apply_import(&app.settings, &preview) {
                    Ok(settings) => {
                        change_settings(app, |current| *current = settings);
                        let kept = crate::settings_transfer::AGENT_CONTROL_KEPT_OFF;
                        if preview.lines.iter().any(|line| line == kept) {
                            app.status = kept.into();
                        }
                    }
                    Err(error) => {
                        app.settings_import = Some(preview);
                        app.status = error;
                        return Task::none();
                    }
                }
                crate::ui::fonts::set_choice(crate::ui::fonts::FontChoice {
                    ui: app.settings.ui_font.clone(),
                    code: app.settings.code_font.clone(),
                    arabic: app.settings.arabic_font.clone(),
                });
            }
        }
        Msg::CancelSettingsImport => app.settings_import = None,
        Msg::DataImport(msg) => return data_import::update(app, *msg),
        Msg::OpenExternal(url) => {
            if !crate::external::is_web_url(&url) {
                app.status = "Only HTTP and HTTPS links can be opened in the browser.".into();
            } else {
                return crate::work::perform(
                    async move { crate::external::open_web_url(&url) },
                    Msg::ExternalOpened,
                );
            }
        }
        Msg::ExternalOpened(Err(error)) => app.status = error,
        Msg::ExternalOpened(Ok(())) => {}
        Msg::AskRestartUpdate => ask_restart(app),
        Msg::AskGoBack => ask_go_back(app),
        Msg::ConfirmGoBack => return confirm_go_back(app),
        Msg::CancelGoBack => cancel_go_back(app),
        Msg::CancelRestartUpdate => cancel_restart(app),
        Msg::ConfirmRestartUpdate => return confirm_restart(app),
        Msg::SetSkillKind(kind) => app.panel.skills.kind = kind,
        Msg::SetSkillFilter(filter) => app.panel.skills.filter = filter,
        Msg::SearchSkills(text) => app.panel.skills.search = text,
        Msg::ReadMcp => return mcp_read(app),
        Msg::McpLoaded(result) => return mcp_loaded(app, result),
        Msg::McpStatusLoaded(report) => mcp_status_loaded(app, report),
        Msg::SearchMcp(text) => app.panel.mcp.query = text,
        Msg::OpenAddMcp => open_add(app),
        Msg::EditMcp(id) => return request_edit(app, id),
        Msg::McpEditLoaded(result) => edit_loaded(app, result),
        Msg::McpForm(edit) => form_edit(app, edit),
        Msg::CloseMcpForm => close_form(app),
        Msg::SaveMcpForm => return save_form(app),
        Msg::RemoveFromMcpForm => {
            let id = app
                .panel
                .mcp
                .form
                .take()
                .and_then(|form| form.editing)
                .map(|target| target.id);
            if let Some(id) = id {
                ask_remove_mcp(app, id);
            }
        }
        Msg::McpSaved(result) => return form_saved(app, result),
        Msg::ToggleMcp(id, enabled) => return toggle_mcp_switch(app, id, enabled),
        Msg::McpChanged(result) => return mcp_changed(app, result),
        Msg::RevealMcp(id) => return reveal(app, id),
        Msg::McpDetail(message) => return mcp_details::update(app, message),
        Msg::McpRevealed(result) => revealed(app, result),
        Msg::OpenMcpConfig(id) => return open_config(app, id),
        Msg::McpConfigOpened(result) => {
            if let Err(error) = result {
                app.panel.mcp.error = Some(error);
            }
        }
        Msg::AskRemoveMcp(id) => ask_remove_mcp(app, id),
        Msg::CancelRemoveMcp => cancel_remove_mcp(app),
        Msg::ConfirmRemoveMcp => return confirm_remove_mcp(app),
        Msg::ReadAgentSettings => {
            if app.agent_settings.loading {
                return Task::none();
            }
            let Some(user_data) = app.agent_settings.user_data.clone() else {
                return Task::none();
            };
            let config = app.agent_settings.claude_config.clone();
            let previous = app.agent_settings.rules.clone();
            app.agent_settings.loading = true;
            return crate::work::perform(
                async move { crate::agent_settings::load(&user_data, config.as_deref(), &previous) },
                Msg::AgentSettingsLoaded,
            );
        }
        Msg::AgentSettingsLoaded(loaded) => {
            app.agent_settings.loading = false;
            app.agent_settings.rules_info = Some(loaded.rules_info);
            app.agent_settings.rules = loaded.rules;
            app.agent_settings.features = loaded.features;
            app.agent_settings.features_file = loaded.features_file;
            app.agent_settings.features_error = loaded.features_error;
        }
        Msg::OpenAgentRules => {
            let Some(path) = app.agent_settings.user_data.clone() else {
                return Task::none();
            };
            app.agent_settings.rules_busy = true;
            return crate::work::perform(
                async move { crate::agent_settings::open_rules(&path) },
                Msg::AgentRulesOpened,
            );
        }
        Msg::AgentRulesOpened(result) => {
            app.agent_settings.rules_busy = false;
            if let Err(error) = result {
                if let Some(info) = app.agent_settings.rules_info.as_mut() {
                    info.errors = vec![error];
                }
            }
        }
        Msg::ReloadAgentRules => {
            let Some(path) = app.agent_settings.user_data.as_deref() else {
                return Task::none();
            };
            if app.agent_settings.rules_busy {
                return Task::none();
            }
            app.agent_settings.rules_busy = true;
            let path = path.to_path_buf();
            let previous = app.agent_settings.rules.clone();
            return crate::work::perform(
                async move { crate::agent_settings::reload_rules(&path, &previous) },
                Msg::AgentRulesReloaded,
            );
        }
        Msg::AgentRulesReloaded(reloaded) => {
            app.agent_settings.rules_busy = false;
            app.agent_settings.rules_info = Some(reloaded.info);
            app.agent_settings.rules = reloaded.rules;
        }
        Msg::SetAgentFeature(id, on) => {
            if app.agent_settings.busy.is_some() {
                return Task::none();
            }
            let Some(path) = app.agent_settings.claude_config.clone() else {
                app.agent_settings.features_error =
                    Some("Claude Code settings folder could not be found.".into());
                return Task::none();
            };
            app.agent_settings.busy = Some(id);
            return crate::work::perform(
                async move { crate::agent_settings::set_feature(&path, id, on) },
                Msg::AgentFeatureUpdated,
            );
        }
        Msg::AgentFeatureUpdated(result) => {
            app.agent_settings.busy = None;
            match result {
                Ok(features) => {
                    app.agent_settings.features = features;
                    app.agent_settings.features_error = None;
                }
                Err(error) => app.agent_settings.features_error = Some(error),
            }
        }
        Msg::CheckAgentVersions => {
            app.agent_versions.checking = true;
            return crate::work::perform(
                async { crate::agent_versions::check(false) },
                Msg::AgentVersionsLoaded,
            );
        }
        Msg::CheckAgentVersionsAgain => {
            app.agent_versions.checking = true;
            return crate::work::perform(
                async { crate::agent_versions::check(true) },
                Msg::AgentVersionsLoaded,
            );
        }
        Msg::AgentVersionsLoaded(rows) => {
            app.agent_versions.checking = false;
            app.agent_versions.rows = rows;
        }
        Msg::InstructionsLoadedFor { folder, entries } => {
            if crate::instruction_files::project_folder(app).as_deref() == Some(folder.as_str()) {
                app.instructions.loading = false;
                app.instructions.entries = entries
                    .into_iter()
                    .map(|(name, result)| match result {
                        Ok(read) => crate::instruction_files::Entry {
                            name,
                            exists: read.exists,
                            stamp: read.stamp,
                            error: None,
                        },
                        Err(error) => crate::instruction_files::Entry {
                            name,
                            exists: false,
                            stamp: None,
                            error: Some(error),
                        },
                    })
                    .collect();
                app.instructions.error = None;
            }
        }
        Msg::EditInstruction(name) => {
            if crate::instruction_files::is_dirty(&app.instructions) {
                app.instructions.pending_open = Some(name);
                app.instructions.confirm_discard = true;
            } else {
                return crate::instruction_files::edit(app, name);
            }
        }
        Msg::InstructionOpenedFor {
            folder,
            name,
            result,
        } => {
            if app.instructions.opening.as_ref() != Some(&(folder.clone(), name))
                || crate::instruction_files::project_folder(app).as_deref() != Some(folder.as_str())
            {
                return Task::none();
            }
            if app.instructions.opening_text.as_deref()
                != Some(app.instructions.editor.text().as_str())
            {
                app.instructions.opening = None;
                app.instructions.opening_text = None;
                return Task::none();
            }
            app.instructions.opening = None;
            app.instructions.opening_text = None;
            match result {
                Ok(read) => {
                    app.instructions.editing_folder = Some(folder);
                    crate::instruction_files::set_editor(&mut app.instructions, read);
                }
                Err(error) => {
                    app.instructions.error = Some(error);
                }
            }
        }
        Msg::OpenInstruction(name) => return crate::instruction_files::open_task(app, name),
        Msg::InstructionOpenedExternally(result) => {
            app.instructions.error = result.err();
        }
        Msg::InstructionOpenFailed(error) => app.instructions.error = Some(error),
        Msg::InstructionEdit(action) => app.instructions.editor.perform(action),
        Msg::SaveInstruction => return crate::instruction_files::save_task(app, false),
        Msg::InstructionSavedFor {
            folder,
            name,
            sent,
            result,
        } => {
            if app.instructions.editing_folder.as_deref() != Some(folder.as_str())
                || app.instructions.editing != Some(name)
            {
                return Task::none();
            }
            match result {
                Ok(stamp) => {
                    let state = &mut app.instructions;
                    state.stamp = Some(stamp);
                    state.original = sent;
                    state.saving_content = None;
                    state.conflict = None;
                    state.error = None;
                    if let Some(entry) = state.entries.iter_mut().find(|entry| entry.name == name) {
                        entry.exists = true;
                        entry.stamp = Some(stamp);
                        entry.error = None;
                    }
                }
                Err(crate::instruction_files::SaveError::Changed(message)) => {
                    app.instructions.saving_content = None;
                    app.instructions.conflict = Some(message);
                }
                Err(error) => {
                    app.instructions.saving_content = None;
                    app.instructions.error = Some(error.message().to_string());
                }
            }
        }
        Msg::ReloadInstruction => {
            if let Some(name) = app.instructions.editing {
                if crate::instruction_files::is_dirty(&app.instructions) {
                    app.instructions.pending_open = Some(name);
                    app.instructions.pending_reload = true;
                    app.instructions.confirm_discard = true;
                } else {
                    return crate::instruction_files::edit(app, name);
                }
            }
        }
        Msg::AskOverwriteInstruction => app.instructions.confirm_overwrite = true,
        Msg::CancelOverwriteInstruction => app.instructions.confirm_overwrite = false,
        Msg::ConfirmOverwriteInstruction => {
            app.instructions.confirm_overwrite = false;
            return crate::instruction_files::save_task(app, true);
        }
        Msg::AskDiscardInstruction => {
            if crate::instruction_files::is_dirty(&app.instructions) {
                app.instructions.pending_open = None;
                app.instructions.pending_folder = None;
                app.instructions.confirm_discard = true;
            } else {
                app.instructions.editing = None;
            }
        }
        Msg::CancelDiscardInstruction => {
            app.instructions.confirm_discard = false;
            app.pages.instructions.pending = None;
            app.instructions.pending_open = None;
            app.instructions.pending_folder = None;
        }
        Msg::ConfirmDiscardInstruction => {
            app.instructions.confirm_discard = false;
            app.instructions.editing = None;
            app.instructions.editing_folder = None;
            app.instructions.opening = None;
            app.instructions.conflict = None;
            app.instructions.pending_reload = false;
            if let Some(folder) = app.pages.instructions.pending.take() {
                return pages::switch_instructions(app, folder);
            }
            if let Some(folder) = app.instructions.pending_folder.take() {
                let opened = use_folder(app, &folder);
                return Task::batch([opened, crate::instruction_files::load(app)]);
            }
            if let Some(name) = app.instructions.pending_open.take() {
                app.instructions.pending_reload = false;
                return crate::instruction_files::edit(app, name);
            }
        }
        Msg::ReadSkills => return skills_read(app),
        Msg::SkillsLoaded(result) => skills_loaded(app, result),
        Msg::ChangeDawshaSkill(op) => return change_skill(app, op),
        Msg::SkillChanged(op, result) => skill_changed(app, op, result),
        Msg::AskRemoveSkill => ask_remove(app),
        Msg::CancelRemoveSkill => cancel_remove(app),
        Msg::ConfirmRemoveSkill => return confirm_remove(app),
        Msg::ConfirmReplaceSkill => return confirm_replace(app),
        Msg::CancelReplaceSkill => cancel_replace(app),
        Msg::ExportSkill(id) => return export_skill(app, id),
        Msg::ExportSkills(ids) => return export_skills(app, ids),
        Msg::OpenSkill(id) => return self::skills::open_skill(app, id),
        Msg::SkillOpened(result) => self::skills::skill_opened(app, result),
        Msg::SkillsExported(result) => skills_exported(app, result),
        Msg::CopySkillPath(path) => return copy_path(app, path),
        Msg::WorkersLoaded {
            generation,
            agent,
            session_id,
            folder,
            result,
        } => workers_loaded(app, generation, &agent, &session_id, &folder, result),
        Msg::InventoryLoaded {
            generation,
            agent,
            session_id,
            folder,
            result,
        } => inventory_loaded(app, generation, &agent, &session_id, &folder, result),
        Msg::ToggleWorker(id) => {
            let state = &mut app.panel.session;
            state.open_worker = if state.open_worker.as_deref() == Some(id.as_str()) {
                None
            } else {
                Some(id)
            };
        }
        Msg::InChat(message) => return in_chat::update(app, message),
        Msg::Timeline(message) => return session_timeline::update(app, message),
        Msg::ChatDraft(text) => chat::draft(app, text),
        Msg::Compose(message) => return chat_box::update(app, message),
        Msg::Dock(message) => return chat_dock::update(app, message),
        Msg::ChatScrolled(position) => return chat::scrolled(app, position),
        Msg::ChatView(message) => return chat_view::update(app, message),
        Msg::ChatPickImage => return chat::pick_image(app),
        Msg::ChatDropImage(path) => return chat::attach_path(app, path),
        Msg::ChatClipboardImage(result) => return chat::clipboard_image(app, result),
        Msg::ChatImageAction(session, turn, image, action) => {
            return chat::image_action(app, session, turn, image, action)
        }
        Msg::ChatLightboxOpen(session, turn, image) => {
            chat::open_lightbox(app, session, turn, image)
        }
        Msg::ChatLightboxClose => chat::close_lightbox(app),
        Msg::ChatLightboxStep(direction) => chat::step_lightbox(app, direction),
        Msg::ChatImageActionDone(result) => match result {
            Ok(message) => app.status = message,
            Err(_) => app.status = "Image not available".into(),
        },
        Msg::ChatImagePicked(session, request, result) => {
            chat::image_picked(app, session, request, result)
        }
        Msg::ChatRemoveImage(path) => chat::remove_image(app, &path),
        Msg::ChatPick(name) => chat::pick(app, &name),
        Msg::Saved(message) => return saved_prompts::apply(app, message),
        Msg::Preset(message) => return presets::apply(app, message),
        Msg::WhatsNew(open) => {
            if open != Some(true) {
                app.whats_new_from = None;
            }
            app.whats_new = open;
        }
        Msg::Highlight(message) => return highlights::apply(app, message),
        Msg::Day(message) => return day::update(app, message),
        Msg::ChatSend => return chat::send(app),
        Msg::ChatSubmit(session) => chat::submit(app, session),
        Msg::ChatRead(session, of, result) => {
            return chat::read_done(app, session, of.as_deref(), result)
        }
        Msg::ChatCommands(commands) => app.chat.commands = commands,
        Msg::MemoryRead(totals) => memory::read(app, totals),
        Msg::LiveStatusRead(read) => live_info::read(app, read),
        Msg::Turn(message) => return turns::update(app, message),
        Msg::Quiet(message) => return quiet::update(app, message),
        Msg::Drawer(message) => return drawer::update(app, message),
        Msg::WhenDone(message) => return when_done::update(app, message),
        Msg::Switch(message) => return chat_switch::update(app, message),
        Msg::ModelLoaded(request, result) => return chat_switch::loaded(app, request, result),
        Msg::Models(catalog) => {
            app.models.catalog = Some(catalog);
            app.models.loading = false;
            if app.chat.compose.complete.is_some() {
                return chat_box::complete(app);
            }
        }
        Msg::ChatStretch(place, result) => chat_memory::stretch_read(app, place, result),
        Msg::ChatSwitched(to, request, result) => {
            return chat_switch::finish(app, to, request, result)
        }
        Msg::HandoverWritten(to, request, read, handover, result) => {
            return chat_switch::written(app, to, request, read, handover, result)
        }
        Msg::RevealHandover => return chat::reveal_handover(app),
        Msg::LimitWarning(message) => app.limit_warning = Some(message),
        Msg::LimitWarningsPlanned(plan) => return limit_warnings_planned(app, plan),
        Msg::UndoAccountSwitch => self::account_switch::undo_switch(app),
        Msg::DismissAccountNotice => app.panel.accounts.notice = None,
        Msg::RetryAccountResume => self::account_resume::retry_resume(app),
        Msg::DismissAccountResume => {
            if !app.panel.accounts.resume_failed.is_empty() {
                app.panel.accounts.resume_failed.remove(0);
            }
        }
        Msg::LimitWarningsDelivered(result) => match result {
            Ok(messages) if !messages.is_empty() => app.limit_warning = Some(messages.join(" ")),
            Ok(_) => {}
            Err(error) => app.status = error,
        },
        Msg::DismissLimitWarning => app.limit_warning = None,
        Msg::MigrateLimitWarned(legacy) => {
            if let Some(merged) =
                dawsha_accounts::migrate_limit_warnings(&app.settings.warned_usage_windows, &legacy)
            {
                change_settings(app, |settings| settings.warned_usage_windows = merged);
            }
        }
        Msg::AccountSuggestion(suggestion) => app.account_suggestion = Some(suggestion),
        Msg::AccountSuggestionDismissed => app.account_suggestion = None,
        Msg::UseSuggestedAccount => {
            if let Some(suggestion) = app.account_suggestion.take() {
                let label = app
                    .panel
                    .accounts
                    .view
                    .as_ref()
                    .and_then(|view| view.rows.iter().find(|row| row.id == suggestion.to_id))
                    .map(|row| row.name.clone())
                    .unwrap_or_else(|| suggestion.to_id.clone());
                app.panel.accounts.confirm = Some(crate::panel::Confirm {
                    op: AccountOp::Switch(suggestion.to_id),
                    label,
                });
            }
        }
        Msg::WindowFocus(focused) => {
            app.window_is_focused = focused;
            return windows::focus_changed(app, focused);
        }
        Msg::AwayPoll(facts) => return windows::away_poll(app, facts),
        Msg::AwayPollError(error) => {
            if !std::mem::replace(&mut app.presence_failure_logged, true) {
                return taskbar::log(error);
            }
        }
        Msg::Title(message) => return title_bar::update(app, message),
        Msg::TaskbarPoll => app.taskbar.retry(),
        Msg::TaskbarUpdated(result) => return taskbar::updated(app, result),
        Msg::Notified(Err(error)) => app.notes.problem = Some(error),
        Msg::Notified(Ok(())) => {}
        Msg::TodoFeedLoaded(rows) => return todo_feed_loaded(app, rows),
        Msg::TodoFeedScanned(read) => {
            let before = std::mem::replace(&mut app.todo_cache, read.cache);
            let linked = todo_feed::link_opened(app, &before);
            return Task::batch([linked, todo_feed_loaded(app, read.rows)]);
        }
        Msg::NotifyActivated(activation) => return notify::activated(app, activation),
        Msg::SetNotifyNeeds(on) => change_settings(app, |s| s.notify_needs = on),
        Msg::SetRemoteAccess(enabled) => self::remote::set_access(app, enabled),
        Msg::SetRemoteAutoReconnect(enabled) => self::remote::set_auto_reconnect(app, enabled),
        Msg::CreateRemotePairingCode => self::remote::create_code(app),
        Msg::SetRemotePermission(permission, enabled) => {
            self::remote::set_permission(app, permission, enabled)
        }
        Msg::AskRemoveRemoteDevice(id) => self::remote::ask_remove(app, &id),
        Msg::ConfirmRemoveRemoteDevice => self::remote::confirm_remove(app),
        Msg::CancelRemoveRemoteDevice => app.remote_remove_device = None,
        Msg::Remote(message) => return self::remote::update(app, message),
        Msg::SetWarnUsageLimits(on) => change_settings(app, |s| s.warn_usage_limits = on),
        Msg::SetNotificationSound(on) => change_settings(app, |s| s.notification_sound = on),
        Msg::SetLongCommandNotifications(on) => {
            change_settings(app, |s| s.notify_long_commands = on)
        }
        Msg::SetCatchUp(on) => change_settings(app, |s| {
            s.home_layout = if on {
                s.home_layout.with("away")
            } else {
                s.home_layout.without("away")
            };
        }),
        Msg::Away(message) => return away_card::handle(app, message),
        Msg::StartupLoaded(result) => startup_loaded(app, result),
        Msg::SetStartWithWindows(on) => {
            return startup_set(on, windows::hides_at_login(&app.settings))
        }
        Msg::SetStartHidden(hidden) => {
            change_settings(app, |settings| settings.start_hidden = hidden);
            return windows::refresh_login_entry(app);
        }
        Msg::SetRecordSessions(on) => set_record_sessions(app, on),
        Msg::ReadRecordings => return read_recordings(app),
        Msg::AskDeleteRecording { id, title } => ask_delete_recording(app, id, title),
        Msg::CancelDeleteRecording => cancel_delete_recording(app),
        Msg::ConfirmDeleteRecording => confirm_delete_recording(app),
        Msg::ReadRecording(id) => {
            recordings::close_replay(app);
            let request = app.recording_request;
            app.recording_replay_request = Some((id.clone(), request));
            let details = app
                .panel
                .recordings
                .entries
                .as_ref()
                .and_then(|entries| entries.iter().find(|entry| entry.id == id));
            let title = details.map_or_else(|| id.clone(), |entry| entry.title.clone());
            let agent = details.map_or_else(|| "shell".to_string(), |entry| entry.agent.clone());
            let duration = details
                .and_then(|entry| {
                    entry
                        .ended_at
                        .map(|ended| ended.saturating_sub(entry.started_at))
                })
                .map_or(0.0, |millis| millis.max(0) as f64);
            return recordings::read_recording(id, title, agent, duration, request);
        }
        Msg::RecordingSearch(query) => recordings::search(app, query),
        Msg::RecordingLoaded(id, request, result) => {
            if app.recording_replay_request.as_ref() == Some(&(id.clone(), request)) {
                app.recording_replay_request = None;
                recordings::recording_loaded(app, id, result);
            }
        }
        Msg::SetReplayPlaying(playing) => {
            if let Some(replay) = app.recording_replay.as_mut() {
                replay.set_playing(playing, std::time::Instant::now());
            }
        }
        Msg::SetRecordingPaused(session, paused) => {
            app.send(Message::SetRecordingPaused { session, paused });
        }
        Msg::ReplaySeek(position_ms) => return recordings::seek(app, Some(position_ms), None),
        Msg::ReplaySeeked(opened, request, result) => {
            return recordings::seeked(app, opened, request, result)
        }
        Msg::ReplaySkipIdle(skip_idle) => return recordings::seek(app, None, Some(skip_idle)),
        Msg::ReplaySearch(query) => return recordings::replay_search(app, query),
        Msg::ReplaySearchRested(request) => return recordings::search_rested(app, request),
        Msg::ReplaySearched(request, hits) => recordings::searched(app, request, hits),
        Msg::ReplaySearchNext => return recordings::jump_next(app),
        Msg::ReplaySearchAt(position) => return recordings::jump(app, position),
        Msg::CopyReplayScreen => {
            let Some(replay) = app.recording_replay.as_ref() else {
                return Task::none();
            };
            let visual = crate::pane::kind_of(&replay.agent).prints_visual_order();
            let text = replay
                .snapshot()
                .lines
                .iter()
                .map(|line| crate::pane::display_line(line, visual))
                .collect::<Vec<_>>()
                .join("\n");
            if text.trim().is_empty() {
                app.status = "The screen is empty at this point.".into();
                return Task::none();
            }
            app.status = "Screen text copied.".into();
            return iced::clipboard::write::<Msg>(text);
        }
        Msg::ReplaySpeed(speed) => {
            if let Some(replay) = app.recording_replay.as_mut() {
                replay.set_speed(speed);
            }
        }
        Msg::CloseRecordingReplay => recordings::close_replay(app),
        Msg::RecordingTitleInput(title) => app.recording_title_draft = title,
        Msg::SaveRecordingTitle => {
            if let Some(replay) = app.recording_replay.as_ref() {
                let is_live = app
                    .panel
                    .recordings
                    .entries
                    .as_ref()
                    .is_some_and(|entries| {
                        entries
                            .iter()
                            .any(|entry| entry.id == replay.id && entry.live)
                    });
                if is_live {
                    if let Some(session) = crate::recordings::session_id(&replay.id) {
                        app.send(Message::SetRecordingTitle {
                            session,
                            title: app.recording_title_draft.clone(),
                        });
                    } else {
                        app.status = "This live recording cannot be renamed yet.".into();
                    }
                } else {
                    app.recording_title_request = app.recording_title_request.saturating_add(1);
                    return recordings::save_recording_title(
                        replay.id.clone(),
                        app.recording_title_request,
                        app.recording_title_draft.clone(),
                    );
                }
            }
        }
        Msg::RecordingTitleSaved(id, request, result) if request == app.recording_title_request => {
            match result {
                Ok(title) => {
                    if let Some(replay) = app
                        .recording_replay
                        .as_mut()
                        .filter(|replay| replay.id == id)
                    {
                        replay.title = title.clone();
                    }
                    if let Some(entries) = app.panel.recordings.entries.as_mut() {
                        if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
                            entry.title = title;
                        }
                    }
                    app.status = "Recording title saved.".into();
                }
                Err(error) => app.status = error,
            }
        }
        Msg::RecordingTitleSaved(_, _, _) => {}
        Msg::RecordingStatsLoaded(request, result) if request == app.recording_stats_request => {
            app.panel.recordings.stats_loading = false;
            match result {
                Ok(stats) => app.panel.recordings.stats = Some(stats),
                Err(error) => app.status = error,
            }
        }
        Msg::RecordingStatsLoaded(_, _) => {}
        Msg::OpenRecordingsFolder => return recordings::open_recordings_folder(),
        Msg::AskDeleteAllRecordings => recordings::ask_delete_all(app),
        Msg::CancelDeleteAllRecordings => recordings::cancel_delete_all(app),
        Msg::ConfirmDeleteAllRecordings => recordings::confirm_delete_all(app),
        Msg::OrchUi(message) => return orch_ui::update(app, message),
        Msg::Factory(message) => return factory::update(app, message),
        Msg::LimitSwitch(message) => return limit_switch::update(app, message),
        Msg::MissionsRead => return missions_read(app),
        Msg::MissionsLoaded(result) => missions_loaded(app, result),
        Msg::SelectMission(id) => select_mission(app, id),
        Msg::SelectMissionTask(index) => return select_task(app, index),
        Msg::MissionNextWorker(index) => app.missions.next_worker = index,
        Msg::MissionLog(key) => missions::toggle_log(app, key),
        Msg::SetMissionTab(tab) => set_tab(app, tab),
        Msg::ListAllMissions(all) => app.missions.all_listed = all,
        Msg::NewMission => missions_wizard::open(app),
        Msg::CancelNewMission => missions_wizard::cancel(app),
        Msg::MissionGoal(action) => missions_wizard::edit_source(app, action),
        Msg::EditMissionPlan => missions_wizard::edit_plan(app),
        Msg::Wizard(message) => return missions_wizard::update(app, message),
        Msg::InspectMissionDiff(index) => return inspect_diff(app, index),
        Msg::MergeMissionTask(index) => return merge_request(app, index),
        Msg::MissionDiffed { merge, refs, shown } => diff_read(app, merge, refs, shown),
        Msg::MissionMerged(result) => return merged(app, result),
        Msg::MissionFolder(folder) => missions_wizard::toggle_repository(app, folder),
        Msg::AnalyzeMission => return missions_wizard::analyze(app),
        Msg::LoadSavedMission(id) => missions_wizard::load_saved_mission(app, &id),
        Msg::MissionAnalyzed(run, result) => return missions_wizard::analyzed(app, run, result),
        Msg::SaveNewMission => return missions_wizard::save(app),
        Msg::MissionSaved(result) => return missions_wizard::saved(app, result),
        Msg::AskMission(action, index) => ask_action(app, action, index),
        Msg::CancelMissionAsk => cancel_ask(app),
        Msg::ConfirmMissionAsk => return confirm_ask(app),
        Msg::MissionCommanded(result) => return command_done(app, result),
        Msg::NewOther => {
            app.new_other = Some(
                match app.panes.get(app.focused).and_then(|p| p.kind.agent()) {
                    Some("codex") => 3,
                    Some("agy") => 1,
                    _ => 2,
                },
            );
        }
        Msg::Start(i) => return own_account::start(app, i, None),
        Msg::StartUi(message) => return start_flow::update(app, message),
        Msg::Race(message) => return race::update(app, message),
        Msg::StartClaude => {
            app.show_new = false;
            self::launch::start_kind(app, Kind::Claude);
        }
        Msg::ToggleWorktreeLaunch => app.worktree_launch = !app.worktree_launch,
        Msg::WorktreeMade(index, account, folder, result) => {
            return worktree_made(app, index, account, folder, result)
        }
        Msg::BranchPicker(message) => return branch_update(app, message),
        Msg::ItemStarted(start) => return item_started(app, start),
        Msg::Focus(i) if i < app.panes.len() => {
            db::beside::release_keys(app);
            care::finish_rename(app, true);
            app.focused = i;
            app.gutters.focused = None;
            care::wake(app, app.panes[i].snapshot.session.0);
            return sessions::focused(app);
        }
        Msg::Focus(_) => {}
        Msg::Commands(message) => return palette::update(app, message),
        Msg::Slow(message) => return slow::update(app, message),
        Msg::Workshop(message) => return workshop::update(app, message),
        Msg::HelperRead(answer) => workshop_helper::read(app, answer),
        Msg::Key(event) => {
            app.modifiers = match &event {
                keyboard::Event::KeyPressed { modifiers, .. }
                | keyboard::Event::KeyReleased { modifiers, .. }
                | keyboard::Event::ModifiersChanged(modifiers) => *modifiers,
            };
            let typed = event;
            let event = crate::input::for_app(&typed);
            if app.carry.held.is_some() && is_escape(&event) {
                app.carry.held = None;
                return Task::none();
            }
            if workshop::key(app, &event) {
                return Task::none();
            }
            if app.layout == Layout::Grid && gutters::key(app, &event) {
                return Task::none();
            }
            if let Some(task) = palette::key_first(app, &typed) {
                return task;
            }
            if let Some(task) = focus_keys::first(app, &event) {
                return task;
            }
            if let Some(task) = dialog_key(app, &event) {
                return task;
            }
            if app.font_menu.is_some()
                && matches!(
                    event,
                    keyboard::Event::KeyPressed {
                        key: keyboard::Key::Named(keyboard::key::Named::Escape),
                        ..
                    }
                )
            {
                app.font_menu = None;
                return Task::none();
            }
            if let Some(task) = settings_screen::key(app, &event) {
                return task;
            }
            if app.layout == Layout::Home && !app.show_settings {
                if let Some(task) = home_arrange::key(app, &event) {
                    return task;
                }
            }
            if let Some(task) = db::agents::key(app, &event) {
                return task;
            }
            if let Some(task) = http::agents::key(app, &event) {
                return task;
            }
            if app.layout == Layout::Http {
                if let Some(task) = http::key(app, &event) {
                    return task;
                }
            }
            if app.panel.accounts.editing_id.is_some() && is_escape(&event) {
                app.panel.accounts.editing_id = None;
                return Task::none();
            }
            if app.chat.quote_comment_focused && is_escape(&event) {
                app.chat.quote_comment_focused = false;
                if let Some(session) = app.chat.active_session() {
                    return iced::widget::operation::focus(composer_id(session));
                }
            }
            return key(app, &event, &typed);
        }
        Msg::ImeCommit(text) => return keys::send_input(app, text.into_bytes()),
        Msg::Paste(Some(text)) if app.chat_shown() => {
            append_draft(app, &text);
        }
        Msg::Paste(Some(text)) if !text.is_empty() => return paste::focused(app, text),
        Msg::Paste(_) if app.chat_shown() => return chat::paste_image(),
        Msg::Paste(_) => return paste::image(app),
        Msg::PastedImage(session, saved) => paste::image_saved(app, session, saved),
        Msg::SnapWindow => {
            let target = if app.chat_shown() {
                app.chat.active_session().map(|session| (session, true))
            } else {
                paste::target(app).map(|session| (session, false))
            };
            let Some((session, chat)) = target else {
                app.status = "Open a session first.".into();
                return self::chat::snap_notice(app, "Open a session first.".into(), None);
            };
            return crate::work::perform(
                async { crate::snap::capture_to_paste() },
                move |result| Msg::SnapCaptured(session, chat, result),
            );
        }
        Msg::SnapCaptured(session, chat, result) => match result {
            Ok(_)
                if !app
                    .panes
                    .iter()
                    .any(|pane| pane.snapshot.session == session && !pane.ended()) =>
            {
                app.status = "The session for that picture is no longer here.".into()
            }
            Ok(path) if chat => return self::chat::snap_captured(app, session, path),
            Ok(path) if !chat => {
                let name = app
                    .panes
                    .iter()
                    .find(|pane| pane.snapshot.session == session)
                    .map_or_else(|| "session".to_owned(), |pane| pane.name.clone());
                app.status = format!("Picture added to {name}");
                let words = app.status.clone();
                paste::image_saved(app, session, Ok(Some(path)));
                return self::chat::snap_notice(app, words, Some(session));
            }
            Ok(_) => {
                app.status = "The active message box changed before the picture was ready.".into()
            }
            Err(error) => {
                let message = if error == "This window does not allow capture." {
                    "This window does not allow pictures.".to_owned()
                } else {
                    error
                };
                app.status.clone_from(&message);
                return self::chat::snap_notice(app, message, Some(session));
            }
        },
        Msg::SnapShortcutError(error) => {
            app.status = error;
            app.keyboard.settings.notice = Some((
                shortcut_settings::SNAP_ID.into(),
                "Another program uses this shortcut. Choose another one.",
            ));
        }
        Msg::SnapChatImagePicked(session, result) => {
            return self::chat::snap_image_picked(app, session, result);
        }
        Msg::Window(id, event) => return window_event(app, id, event),
        Msg::WindowVisible(visible) => {
            if visible && !app.window_visible {
                app.taskbar.made_anew();
            }
            app.window_visible = visible;
            return windows::focus_changed(app, visible);
        }
        Msg::Quit => return request_quit(app),
        Msg::CancelQuit => {
            app.confirm_quit = None;
            app.restart_after_quit = false;
        }
        Msg::ConfirmQuit => {
            app.confirm_quit = None;
            if app.restart_after_quit {
                app.restart_after_quit = false;
                return update::install_ready_update(app);
            }
            return windows::quit(app);
        }
        Msg::ToggleMini => {
            app.show_view_menu = false;
            app.show_more = false;
            app.show_mini_menu = false;
            return toggle_mini(app);
        }
        Msg::MiniToggleMenu => app.show_mini_menu = !app.show_mini_menu,
        Msg::ToggleViewMenu => app.show_view_menu = !app.show_view_menu,
        Msg::MiniFocus(i) => {
            let focus = update(app, Msg::Focus(i));
            return Task::batch([focus, show_main(app.main_window)]);
        }
        Msg::MiniSelect(session) => return mini_state::select(app, session),
        Msg::MiniDraft(text) => mini_state::draft(app, text),
        Msg::MiniSend => return mini_state::send(app),
        Msg::Mini(message) => return mini_state::update_mini(app, message),
        Msg::MiniReview(session) => return windows::mini_review(app, session),
        Msg::MiniHide(index) => {
            if let Some(session) = app.panes.get(index).map(|pane| pane.snapshot.session.0) {
                app.mini_hidden.insert(session);
            }
        }
        Msg::MiniUnhide => app.mini_hidden.clear(),
        Msg::MiniToggleFold => {
            change_settings(app, |settings| settings.mini_folded = !settings.mini_folded);
            return self::windows::fold_mini(app);
        }
        Msg::MiniToggleCompact => change_settings(app, |settings| {
            settings.mini_compact = !settings.mini_compact
        }),
        Msg::MiniToggleIdle => change_settings(app, |settings| {
            settings.mini_idle_open = !settings.mini_idle_open
        }),
        Msg::MiniNew => mini_state::open_start(app),
        Msg::MiniToggleSound => change_settings(app, |settings| {
            settings.notification_sound = !settings.notification_sound
        }),
        Msg::PetPressed => {
            pet_counted(app);
            let waiting = mini::rows(&app.panes)
                .into_iter()
                .find(|row| row.pill == Pill::NeedsYou);
            if let Some(row) = waiting {
                return update(app, Msg::MiniFocus(row.pane));
            }
        }
        Msg::SetCompanion(on) => change_settings(app, |s| s.companion = on),
        Msg::Hover(i, point) => hover(app, i, point),
        Msg::Press(i) => {
            db::beside::release_keys(app);
            app.gutters.focused = None;
            care::finish_rename(app, true);
            drawer::blur(app);
            workshop::pressed(app, i);
            press(app, i);
        }
        Msg::Release => pointer::release(app),
        Msg::DoubleClick(i) => select_word(app, i),
        Msg::Wheel(i, delta) => wheel(app, i, delta),
        Msg::AskClose(i) => ask_close(app, i),
        Msg::CancelClose => app.confirm_close = None,
        Msg::AskBridge(action) => bridge::ask_bridge(app, action),
        Msg::CancelBridge => app.confirm_bridge = None,
        Msg::ConfirmBridge => confirm_bridge(app),
        Msg::ConfirmClose => confirm_close(app),
        Msg::SettingsScroll(y) => {
            return iced::widget::operation::scroll_to(
                crate::view::settings::scroll_id(),
                iced::widget::scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            );
        }
        Msg::ToggleSettings => {
            if app.show_settings {
                background::close_settings(app);
            } else {
                app.show_settings = true;
                // The projects list is out of sight in Settings, and nothing of it may stay open over the page.
                care::finish_rename(app, true);
                app.sidebar.menu = None;
                app.sidebar.hover = None;
            }
            app.show_folders = false;
            if app.show_settings {
                let setup = self::folders::refresh_setup(app);
                let bridge = self::folders::read_bridge(app);
                let mcp = mcp_show(app);
                let connected = connected_accounts::open(app);
                let instructions = crate::instruction_files::load(app);
                let skill = settings_screen::entered(app);
                let agents = update(app, Msg::ReadAgentSettings);
                let versions = update(app, Msg::CheckAgentVersions);
                if !app.font_families_loading {
                    app.font_families = None;
                    app.font_families_loading = true;
                    let fonts = crate::work::perform(
                        async { crate::font_list::load_system_families() },
                        Msg::FontsLoaded,
                    );
                    return Task::batch([
                        setup,
                        bridge,
                        startup_read(),
                        fonts,
                        mcp,
                        instructions,
                        skill,
                        agents,
                        versions,
                        connected,
                    ]);
                }
                return Task::batch([
                    setup,
                    bridge,
                    startup_read(),
                    mcp,
                    instructions,
                    skill,
                    agents,
                    versions,
                    connected,
                ]);
            }
            app.connected_accounts.request = app.connected_accounts.request.saturating_add(1);
            app.connected_accounts.busy = false;
            app.connected_accounts.token_account = None;
            app.connected_accounts.token_draft.clear();
            app.connected_accounts.remove_account = None;
            app.font_menu = None;
        }
        Msg::FontMenu(slot) => {
            app.font_menu = if app.font_menu == Some(slot) {
                None
            } else {
                Some(slot)
            };
            app.font_search.clear();
        }
        Msg::FontSearch(query) => app.font_search = query,
        Msg::ShowAllFonts(show) => app.show_all_fonts = show,
        Msg::FontsLoaded(families) => {
            crate::ui::fonts::set_choice(effective_fonts(&app.settings, &families));
            app.font_families = Some(families);
            app.font_families_loading = false;
            resize_all(app);
        }
        Msg::PickFont(slot, name) => {
            change_settings(app, |settings| {
                apply_font_choice(settings, slot, Some(name))
            });
            if slot == crate::ui::fonts::FontSlot::Code {
                resize_all(app);
            }
            app.font_menu = None;
            app.font_search.clear();
        }
        Msg::ResetFonts => {
            change_settings(app, reset_font_choices);
            reset_font_choices(&mut app.settings);
            resize_all(app);
            app.font_menu = None;
            app.font_search.clear();
        }
        Msg::SetLayout(Layout::Chat) => return chat::open(app),
        Msg::FromPane(..) | Msg::PaneChat(..) => {}
        Msg::SetLayout(layout) => {
            orch_ui::leave(app);
            factory::leave(app, layout);
            http::tree_ops::remember_return(app, layout);
            if app.show_settings {
                background::close_settings(app);
            }
            care::finish_rename(app, true);
            if app.layout == Layout::Files && layout != Layout::Files {
                app.files.bottom_panel_drag_start = None;
                app.files.column_drag_start = None;
                app.files.watch = None;
                if let Some(cancel) = app.files.timeline.search_cancel.take() {
                    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            recordings::leave_replay(app);
            if layout != Layout::Services {
                app.services.runtime.stop_container_log();
            }
            if layout != Layout::Workshop {
                workshop::left(app);
            }
            app.layout = layout;
            sessions::chosen(app, layout);
            if let Some(task) = pages::show(app, layout) {
                app.show_more = false;
                resize_all(app);
                return task;
            }
            if layout == Layout::Databases {
                app.services.page = crate::services_ui::Page::Databases;
            }
            app.show_more = false;
            app.show_limits = false;
            resize_all(app);
            if layout == Layout::Skills {
                return skills_show(app);
            }
            if layout == Layout::Home {
                return home_show(app);
            }
            if layout == Layout::Slow {
                return slow::show(app);
            }
            if layout == Layout::Orchestrator {
                return factory::show(app);
            }
            if layout == Layout::Missions {
                return missions_show(app);
            }
            if matches!(layout, Layout::Services | Layout::Databases) {
                if layout == Layout::Databases
                    || app.services.page == crate::services_ui::Page::Databases
                {
                    let services = services_show(app);
                    let databases = db::load(app);
                    return Task::batch([services, databases]);
                }
                return services_show(app);
            }
            if layout == Layout::Delivery {
                return work::show(app);
            }
            if layout == Layout::TeamBoard {
                return team_board::open(app);
            }
            if layout == Layout::Workshop {
                return team_board::saved(app);
            }
            if layout == Layout::Files {
                return files_tick(app);
            }
            if layout == Layout::Http && app.http.workspace.is_none() {
                return http::update(app, http::HttpMsg::Load);
            }
        }
        Msg::Tools(message) => return tools::update(app, message),
        Msg::Term(message) => return term_tools::update(app, message),
        Msg::Clips(message) => return clips::update(app, message),
        Msg::Notes(message) => return clips::update_notes(app, message),
        Msg::SetClipboardHistory(on) => change_settings(app, |s| s.clipboard_history = on),
        Msg::Databases(message) => return db::update(app, message),
        Msg::Cycle(forward) => cycle(app, forward),
        Msg::DismissStatus => app.status.clear(),
        Msg::ToggleResume => {
            app.shell_history.open = false;
            app.shell_history.request = app.shell_history.request.saturating_add(1);
            app.resume_check_request = app.resume_check_request.saturating_add(1);
            app.show_resume = !app.show_resume;
            app.show_folders = false;
            app.show_new = false;
            app.show_more = false;
            app.show_limits = false;
            background::close_settings(app);
            if app.show_resume {
                app.resume_ui = Default::default();
                app.resumable = None;
                app.resume_project = app.settings.folder.clone();
                app.resume_agent = None;
                app.resume_query.clear();
                let focus = iced::widget::operation::focus(resume_picker::search_id());
                return Task::batch([focus, self::resume::refresh(app)]);
            }
            app.resume_request = app.resume_request.saturating_add(1);
        }
        Msg::ResumeList {
            request,
            entries,
            stamps,
            missing,
        } => {
            if request == app.resume_request && app.show_resume {
                let replaced: Vec<String> = stamps.keys().cloned().collect();
                let existing = app.resumable.take().unwrap_or_default();
                let retained = existing.into_iter().filter(|entry| {
                    !replaced
                        .iter()
                        .any(|folder| crate::recent::same(folder, &entry.folder))
                });
                let mut listed: Vec<ResumeEntry> = retained.chain(entries).collect();
                listed.sort_by_key(|entry| std::cmp::Reverse(entry.session.modified));
                app.resumable = Some(listed);
                app.resume_stamps.extend(stamps);
                app.resume_missing.retain(|folder| {
                    !replaced
                        .iter()
                        .any(|changed| crate::recent::same(changed, folder))
                });
                app.resume_missing.extend(missing);
                app.resume_watcher_ready = true;
                app.resume_loading = false;
                app.resume_loaded_at = Some(std::time::Instant::now());
                return resume_picker::load_details(app);
            }
        }
        Msg::ResumeProbed {
            request,
            stamps,
            missing,
        } => return self::resume::probed(app, request, stamps, missing),
        Msg::Resume(entry) => return resume(app, &entry),
        Msg::ResumeChecked {
            request,
            entry,
            result,
        } => resume_checked(app, request, entry, result),
        Msg::Picker(message) => return resume_picker::update(app, message),
        Msg::ResumeProject(project) => {
            app.resume_ui.selected = 0;
            app.resume_project = project;
        }
        Msg::ResumeAgent(agent) => {
            app.resume_ui.selected = 0;
            app.resume_agent = agent;
        }
        Msg::ResumeQuery(query) => {
            app.resume_ui.selected = 0;
            app.resume_query = query;
            return resume_picker::load_details(app);
        }
        Msg::ToggleShellHistory => {
            let open = !app.shell_history.open;
            app.show_new = false;
            app.resume_request = app.resume_request.saturating_add(1);
            app.resume_check_request = app.resume_check_request.saturating_add(1);
            app.show_resume = false;
            app.show_folders = false;
            app.shell_history.open = open;
            if open {
                let folder = self::shell_history::project_folder(app);
                app.shell_history.folder = Some(folder.clone());
                app.shell_history.entries = None;
                app.shell_history.loading = true;
                app.shell_history.request = app.shell_history.request.saturating_add(1);
                app.shell_history_query.clear();
                return self::shell_history::load(folder, app.shell_history.request);
            } else {
                app.shell_history.request = app.shell_history.request.saturating_add(1);
            }
        }
        Msg::ShellHistoryLoaded {
            folder,
            request,
            entries,
        } => {
            if app.shell_history.open
                && request == app.shell_history.request
                && app.shell_history.folder.as_deref() == Some(&folder)
            {
                match entries {
                    Ok((entries, recovered)) => {
                        app.shell_history.entries = Some(entries);
                        if recovered && !app.shell_history.recovery_reported {
                            app.status =
                                "Damaged shell history was moved aside. A new history has started."
                                    .into();
                            app.shell_history.recovery_reported = true;
                        }
                    }
                    Err(error) => {
                        app.shell_history.entries = Some(Vec::new());
                        app.status = error;
                    }
                }
                app.shell_history.loading = false;
            }
        }
        Msg::ShellHistorySaved(Ok(recovered)) => {
            if recovered && !app.shell_history.recovery_reported {
                app.status =
                    "Damaged shell history was moved aside. A new history has started.".into();
                app.shell_history.recovery_reported = true;
            }
        }
        Msg::ShellHistorySaved(Err(error)) => app.status = error,
        Msg::TypeShellHistory(command) => {
            app.shell_history.open = false;
            if let Some(session) = app.panes.get(app.focused).map(|p| p.snapshot.session) {
                let bytes = command.into_bytes();
                when_done::typed(app, session, &bytes);
                app.send(dawsha_core::message::Message::Input { session, bytes });
            }
        }
        Msg::ShellHistorySearch(query) => app.shell_history_query = query,
        Msg::ToggleFolders => {
            app.shell_history.open = false;
            app.shell_history.request = app.shell_history.request.saturating_add(1);
            app.resume_check_request = app.resume_check_request.saturating_add(1);
            app.show_folders = !app.show_folders;
            app.show_more = false;
            app.show_limits = false;
            background::close_settings(app);
            app.show_new = false;
        }
        Msg::ToggleNew => {
            app.resume_request = app.resume_request.saturating_add(1);
            app.resume_check_request = app.resume_check_request.saturating_add(1);
            app.shell_history.request = app.shell_history.request.saturating_add(1);
            app.shell_history.open = false;
            app.show_new = !app.show_new;
            app.new_other = None;
            app.show_folders = false;
            app.show_resume = false;
            app.show_more = false;
            app.show_limits = false;
            background::close_settings(app);
        }
        Msg::ToggleMore => clips::toggle_more(app),
        Msg::PickFolder => {
            app.show_folders = false;
            return pick_folder(app.settings.folder.clone());
        }
        Msg::Picked(Some(folder)) => return folders::picked(app, folder),
        Msg::UseFolder(folder) => {
            if crate::instruction_files::is_dirty(&app.instructions) {
                app.instructions.pending_folder = Some(folder);
                app.instructions.pending_open = None;
                app.instructions.confirm_discard = true;
                return Task::none();
            }
            app.connected_accounts.request = app.connected_accounts.request.saturating_add(1);
            app.connected_accounts.busy = false;
            app.connected_accounts.token_account = None;
            app.connected_accounts.token_draft.clear();
            app.connected_accounts.remove_account = None;
            let opened = use_folder(app, &folder);
            if app.show_settings {
                let rules = crate::instruction_files::load(app);
                return Task::batch([opened, rules]);
            }
            return opened;
        }
        Msg::RegisterProject { folder, name } => add_project(app, &folder, name.as_deref()),
        Msg::Picked(None) => {}
        Msg::SetTheme(theme) => change_settings(app, |s| s.theme = theme),
        Msg::LanternOffer(message) => lantern_offer::apply(app, message),
        Msg::SetAccent(accent) => change_settings(app, |s| s.accent = accent),
        Msg::PickBackground => return background::pick(),
        Msg::BackgroundPicked(path) => return background::picked(app, path),
        Msg::BackgroundLoaded(request, result) => background::loaded(app, request, result),
        Msg::SetBackgroundShown(shown) => return background::set_shown(app, shown),
        Msg::PreviewBackgroundDim(dim) => background::preview_dim(app, dim),
        Msg::ReleaseBackgroundDim => return background::release(app),
        Msg::PreviewBackgroundBlur(blur) => background::preview_blur(app, blur),
        Msg::ReleaseBackgroundBlur => return background::release(app),
        Msg::RemoveBackground => background::remove(app),
        Msg::OpenConnectedAccounts => {
            app.settings_section = SettingsSection::ConnectedAccounts;
            if !app.show_settings {
                return update(app, Msg::ToggleSettings);
            }
        }
        Msg::SetDevopsRefresh(minutes) => {
            if [1, 5, 10, 15].contains(&minutes) {
                change_settings(app, |settings| settings.devops_refresh_minutes = minutes);
            }
        }
        Msg::FontSize(size) => {
            change_settings(app, |s| s.font_size = size.clamp(8.0, 32.0));
            resize_all(app);
        }
        Msg::SetConfirmClose(on) => change_settings(app, |s| s.confirm_close = on),
        Msg::SetMiniOnMinimize(on) => change_settings(app, |s| s.mini_on_minimize = on),
        Msg::SetKeepMissingFolders(on) => {
            change_settings(app, |s| s.agent_status.keep_missing_folders = on);
        }
        Msg::SetupCommandEdit(action) => {
            app.setup_command_editor.perform(action);
        }
        Msg::SetupPatternsEdit(action) => {
            if !(app.checks.reading_setup() && action.is_edit()) {
                app.setup_patterns_editor.perform(action);
            }
        }
        Msg::SettingsChecked(answer) => self::folders::checked(app, answer),
        Msg::SaveWorktreeInclude => {
            if app.checks.reading_setup() {
                app.status = "The project's local files are still being read.".to_string();
            } else if let Some(folder) = app.settings.folder.clone() {
                let patterns = app.setup_patterns_editor.text();
                match dawsha_workspace::save_worktree_setup(
                    &mut app.setup_checkouts,
                    &folder,
                    &patterns,
                    std::time::Instant::now(),
                ) {
                    Ok(()) => app.status = "Local files to copy were saved.".to_string(),
                    Err(error) => app.status = error,
                }
            }
        }
        Msg::SetupCommandSuggestion(command) => {
            let existing = app.setup_command_editor.text().trim().to_string();
            let text = if existing.is_empty() {
                command
            } else {
                format!("{existing}\n{command}")
            };
            app.setup_command_editor = text_editor::Content::with_text(&text);
        }
        Msg::SaveSetupCommand => {
            if let Some(folder) = app.settings.folder.clone() {
                let command = app.setup_command_editor.text();
                let mut next = app.settings.clone();
                match crate::settings::save_setup_command(&mut next, &folder, &command) {
                    Ok(()) => change_settings(app, |settings| *settings = next),
                    Err(error) => app.status = error,
                }
            }
        }
        Msg::RetryWorktreeSetup(cwd) => self::worktree_flow::retry_setup(app, &cwd),
        Msg::StartAnywayWorktreeSetup(cwd) => self::worktree_flow::start_anyway(app, &cwd),
    }
    Task::none()
}

fn effective_fonts(
    settings: &Settings,
    families: &[crate::font_list::FontFamily],
) -> crate::ui::fonts::FontChoice {
    let available = |saved: &Option<String>| {
        saved
            .as_ref()
            .filter(|name| {
                families
                    .iter()
                    .any(|font| font.name.eq_ignore_ascii_case(name))
            })
            .cloned()
    };
    crate::ui::fonts::FontChoice {
        ui: available(&settings.ui_font),
        code: available(&settings.code_font),
        arabic: available(&settings.arabic_font),
    }
}

fn position(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == session)
}
