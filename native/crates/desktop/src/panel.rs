//! The right side panel: whether it is open, which tab shows, and what each tab has loaded. The window's messages that
//! change it are handled in `app::panel`; the drawing is in `view::panel`.

use crate::accounts_view::AccountsView;
use crate::mcp_form::McpForm;
use crate::mcp_service::McpSnapshot;
use crate::services::AccountOp;
use crate::session_outputs::SessionOutput;
use crate::skills_view::{SkillFilter, SkillKind};
use crate::usage_view::UsageView;
use dawsha_agents::inventory::ChatInventory;
use dawsha_agents::worker_logs::WorkerRow;
use dawsha_core::recording::RecordingEntry;
use dawsha_mcp::McpStatusReport;
use dawsha_skills::{SkillEntry, SkillStatus};
use std::time::{Duration, Instant};

/// How long the Usage tab waits before it reads the usage again while it is open (the Electron Usage view refreshes every 30 s).
pub const USAGE_REFRESH: Duration = Duration::from_secs(30);
/// How long the Session tab waits before it reads the session log again while it is open (the Electron Session tab refreshes every 3 s).
pub const SESSION_REFRESH: Duration = Duration::from_secs(3);
/// How often the In this chat tab refreshes cross-agent workers (Electron scans every 10 seconds).
pub const WORKERS_REFRESH: Duration = Duration::from_secs(10);
/// How long the Accounts tab waits before it asks for the limits again while it is open (Electron's limits tick is a minute).
pub const LIMITS_REFRESH: Duration = Duration::from_secs(60);

/// The side panel's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelTab {
    /// The saved Claude accounts.
    #[default]
    Accounts,
    /// Today's and this week's usage.
    Usage,
    /// The installed skills and agents, and the Dawsha skill.
    Skills,
    /// The focused session's context and the files it wrote.
    Session,
    /// The focused session's live chat inventory.
    InChat,
    /// The sessions the supervisor has recorded.
    Recordings,
}

impl PanelTab {
    /// The tab with this lower-case name (`accounts`, `usage`, `skills`, `session`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "accounts" => Some(Self::Accounts),
            "usage" => Some(Self::Usage),
            "skills" => Some(Self::Skills),
            "session" => Some(Self::Session),
            "in this chat" | "in_chat" => Some(Self::InChat),
            "recordings" => Some(Self::Recordings),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
/// Everything the side panel remembers.
pub struct Panel {
    /// Whether the panel is shown.
    pub open: bool,
    /// The tab that is shown.
    pub tab: PanelTab,
    /// The Usage tab's data.
    pub usage: UsageState,
    /// The Accounts tab's data.
    pub accounts: AccountsState,
    /// The Skills tab's data.
    pub skills: SkillsState,
    /// The MCP servers section of Settings' data.
    pub mcp: McpState,
    /// The Session tab's data.
    pub session: SessionState,
    /// The Recordings tab's data.
    pub recordings: RecordingsState,
}

/// What the Usage tab has loaded.
#[derive(Debug, Default)]
pub struct UsageState {
    /// The last usage that loaded.
    pub view: Option<UsageView>,
    /// Why the last read failed, when it did.
    pub error: Option<String>,
    /// True while a read is running.
    pub loading: bool,
    /// When the last read finished.
    pub loaded_at: Option<Instant>,
}

/// What the Accounts tab has loaded.
#[derive(Debug, Default)]
pub struct AccountsState {
    /// The accounts as they were last read.
    pub view: Option<AccountsView>,
    /// Why the last action or read failed, when it did.
    pub error: Option<String>,
    /// A sentence about the last action, such as what it switched to.
    pub message: Option<String>,
    /// True while an action or a read is running.
    pub busy: bool,
    /// The change waiting for the user's confirmation.
    pub confirm: Option<Confirm>,
    /// When the accounts were last asked for, with the limits that are due fetched.
    pub refreshed_at: Option<Instant>,
}

/// A switch or removal waiting for the user to confirm it, with the account's name for the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The change to make on confirm.
    pub op: AccountOp,
    /// The account's name, shown in the dialog's message and on its button.
    pub label: String,
}

/// What the Skills tab has loaded and what the user has picked in it.
#[derive(Debug, Default)]
pub struct SkillsState {
    /// Every installed skill and agent, as last scanned; None until the first scan finishes.
    pub entries: Option<Vec<SkillEntry>>,
    /// The Dawsha skill's state for Claude and Codex, as last read.
    pub status: Option<SkillStatus>,
    /// Whether the list shows skills or agents.
    pub kind: SkillKind,
    /// Which provider's items the list shows.
    pub filter: SkillFilter,
    /// The search text, matched against names, paths and projects.
    pub search: String,
    /// Why the last scan or change failed, when it did.
    pub error: Option<String>,
    /// A sentence about the last change or export, such as what was exported.
    pub message: Option<String>,
    /// True while a scan, change or export is running.
    pub busy: bool,
    /// True while the Remove question for the Dawsha skill is open.
    pub confirm_remove: bool,
}

/// What the MCP section of Settings has loaded, the form while it is open, and the Remove question waiting for confirmation.
#[derive(Debug, Default)]
pub struct McpState {
    /// The servers as last read; None until the first read finishes.
    pub snapshot: Option<McpSnapshot>,
    /// Claude Code's live status for the servers, as last checked.
    pub status: Option<McpStatusReport>,
    /// True while the status check runs.
    pub status_loading: bool,
    /// Why the last read or change failed, when it did.
    pub error: Option<String>,
    /// True while a read or a change runs.
    pub busy: bool,
    /// The search text, matched against names and scopes.
    pub query: String,
    /// The Add or Edit form, while it is open.
    pub form: Option<McpForm>,
    /// The server the user asked to remove, until they confirm or cancel.
    pub confirm_remove: Option<McpRemove>,
}

/// A server waiting to be removed, with the name for the dialog's message and button and where it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpRemove {
    /// The listed server's id.
    pub id: String,
    /// The server's name, shown in the dialog.
    pub name: String,
    /// The agent, scope and file the server is saved in, shown in the dialog.
    pub place: String,
}

/// The cards of the In this chat tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChatCard {
    /// The plan's steps.
    Todo,
    /// Connector servers and their calls.
    Connectors,
    /// Files read and changed.
    Files,
    /// Skills used.
    Skills,
    /// Published pages.
    Artifacts,
    /// Pull requests.
    Pulls,
    /// Sub-agents and workers.
    Helpers,
}

/// Which files the Files card lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileFilter {
    /// Every file.
    #[default]
    All,
    /// Edited or created files.
    Changed,
    /// Files only read.
    Read,
}

/// What the user opened and folded in the In this chat tab.
#[derive(Debug, Default)]
pub struct InChatUi {
    /// Cards folded to their title.
    pub folded: std::collections::BTreeSet<ChatCard>,
    /// The connector whose calls are listed.
    pub open_connector: Option<String>,
    /// Folders closed in the file tree.
    pub closed_folders: std::collections::BTreeSet<String>,
    /// Which files are listed.
    pub filter: FileFilter,
    /// Whether the pull requests that are not open are listed.
    pub earlier_open: bool,
}

/// A press in the In this chat tab.
#[derive(Debug, Clone)]
pub enum InChatMsg {
    /// Folds or unfolds a card.
    Fold(ChatCard),
    /// Opens or closes a connector's calls.
    Connector(String),
    /// Opens or closes a folder of the file tree.
    Folder(String),
    /// Picks which files are listed.
    Filter(FileFilter),
    /// Shows or hides the earlier pull requests.
    Earlier,
}

impl InChatUi {
    /// Applies one press.
    pub fn update(&mut self, message: InChatMsg) {
        match message {
            InChatMsg::Fold(card) => {
                if !self.folded.remove(&card) {
                    self.folded.insert(card);
                }
            }
            InChatMsg::Connector(name) => {
                let open = self.open_connector.as_ref() == Some(&name);
                self.open_connector = (!open).then_some(name);
            }
            InChatMsg::Folder(path) => {
                if !self.closed_folders.remove(&path) {
                    self.closed_folders.insert(path);
                }
            }
            InChatMsg::Filter(filter) => self.filter = filter,
            InChatMsg::Earlier => self.earlier_open = !self.earlier_open,
        }
    }

    /// Forgets what belonged to one session; folded cards stay folded.
    pub fn leave_session(&mut self) {
        self.open_connector = None;
        self.closed_folders.clear();
        self.filter = FileFilter::default();
        self.earlier_open = false;
    }
}

/// What the Session tab has loaded for the focused pane.
#[derive(Debug, Default)]
pub struct SessionState {
    /// The files the session wrote, newest first, as last read.
    pub outputs: Vec<SessionOutput>,
    /// True once a read has finished, so an empty list can say it has nothing to show.
    pub loaded: bool,
    /// Why the last read failed, when it did.
    pub error: Option<String>,
    /// True while a read is running.
    pub loading: bool,
    /// When the last read finished.
    pub loaded_at: Option<Instant>,
    /// Cross-agent workers linked to the focused session.
    pub workers: Vec<WorkerRow>,
    /// What is opened and folded in the In this chat tab.
    pub ui: InChatUi,
    /// What the reads remember between refreshes.
    pub(crate) reader: std::sync::Arc<std::sync::Mutex<crate::app::chat_reader::ChatReader>>,
    /// True while a process and worker-log scan is running.
    pub workers_loading: bool,
    /// When the worker list was last refreshed.
    pub workers_loaded_at: Option<Instant>,
    /// Worker request generation used to discard late answers.
    pub workers_generation: u64,
    /// The worker whose detail row is open.
    pub open_worker: Option<String>,
    /// Why the worker scan failed.
    pub workers_error: Option<String>,
    /// Parsed to-dos, transcript helpers, connectors, skills and pull requests.
    pub inventory: ChatInventory,
    /// True while the focused transcript inventory is being refreshed.
    pub inventory_loading: bool,
    /// When the focused transcript inventory was last refreshed.
    pub inventory_loaded_at: Option<Instant>,
    /// Generation used to discard stale focused-session inventory replies.
    pub inventory_generation: u64,
    /// Why the focused transcript inventory could not be read.
    pub inventory_error: Option<String>,
}

/// What the Recordings tab has loaded and the delete waiting for confirmation.
#[derive(Debug, Default)]
pub struct RecordingsState {
    /// The recordings the supervisor listed, newest first; None until the first list arrives.
    pub entries: Option<Vec<RecordingEntry>>,
    /// The recording the user asked to delete, until they confirm or cancel.
    pub confirm: Option<RecordingDelete>,
}

/// A recording waiting to be deleted, with its title for the dialog's message and button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingDelete {
    /// The recording's id, as the supervisor lists it.
    pub id: String,
    /// The recording's title, shown in the dialog.
    pub title: String,
}

impl Panel {
    /// True when the Usage tab is open and its last read is older than [`USAGE_REFRESH`] (or it has never been read).
    pub fn usage_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::Usage
            && !self.usage.loading
            && self
                .usage
                .loaded_at
                .is_none_or(|at| now.duration_since(at) >= USAGE_REFRESH)
    }

    /// True when the Accounts tab is open, idle, and its last refresh is older than [`LIMITS_REFRESH`] (or it has never run).
    pub fn limits_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::Accounts
            && !self.accounts.busy
            && self
                .accounts
                .refreshed_at
                .is_none_or(|at| now.duration_since(at) >= LIMITS_REFRESH)
    }

    /// True when the Session tab is open and its last read is older than [`SESSION_REFRESH`] (or it has never been read).
    pub fn session_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::Session
            && !self.session.loading
            && self
                .session
                .loaded_at
                .is_none_or(|at| now.duration_since(at) >= SESSION_REFRESH)
    }

    /// True when In this chat is visible and its worker scan is due.
    pub fn workers_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::InChat
            && !self.session.workers_loading
            && self
                .session
                .workers_loaded_at
                .is_none_or(|at| now.duration_since(at) >= WORKERS_REFRESH)
    }

    /// True when the visible inventory transcript has not been refreshed within the session interval.
    pub fn inventory_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::InChat
            && !self.session.inventory_loading
            && self
                .session
                .inventory_loaded_at
                .is_none_or(|at| now.duration_since(at) >= SESSION_REFRESH)
    }
}
