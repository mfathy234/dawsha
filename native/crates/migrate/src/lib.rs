//! Brings the released app's data into the native data folder. The released profile is only ever read:
//! the ticked stores are copied into a staging folder, merged there with what is already here, and put in
//! place behind a journal, with the changed native files copied to `backups/` first.

mod apply;
mod files;
mod journal;
pub mod json_merge;
mod plan;
mod scan;
mod stage;

pub use apply::{apply, apply_stopping_after, Outcome};
pub use journal::{resume, undo, undo_list, Resumed, Undone};
pub use plan::{Merged, SettingsCodec};
pub use scan::{scan, Item, Scan};
pub use stage::{stage, Staged};

/// One tick box of the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Projects,
    Prompts,
    Preferences,
    Schedules,
    Snapshots,
    Notifications,
    ShellHistory,
    Connections,
    Breakpoints,
    Missions,
    FileVersions,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Projects,
        Kind::Prompts,
        Kind::Preferences,
        Kind::Schedules,
        Kind::Snapshots,
        Kind::Notifications,
        Kind::ShellHistory,
        Kind::Connections,
        Kind::Breakpoints,
        Kind::Missions,
        Kind::FileVersions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Projects => "Projects, layouts and open panes",
            Kind::Prompts => "Saved prompts",
            Kind::Preferences => "Preferences, Home and highlight rules",
            Kind::Schedules => "Schedules and queued prompts (switched off)",
            Kind::Snapshots => "Layout snapshots",
            Kind::Notifications => "Notification history",
            Kind::ShellHistory => "Shell command history",
            Kind::Connections => "Database connections (without passwords)",
            Kind::Breakpoints => "Breakpoints",
            Kind::Missions => "Missions (paused)",
            Kind::FileVersions => "File version history",
        }
    }

    /// The word one of this store's counted things is called.
    pub fn unit(self) -> &'static str {
        match self {
            Kind::Projects => "project",
            Kind::Prompts => "prompt",
            Kind::Preferences => "setting",
            Kind::Schedules => "entry",
            Kind::Snapshots => "snapshot",
            Kind::Notifications => "notification",
            Kind::ShellHistory => "command",
            Kind::Connections => "connection",
            Kind::Breakpoints => "project",
            Kind::Missions => "mission",
            Kind::FileVersions => "file",
        }
    }

    /// The stores that come out of the released settings file.
    pub fn in_settings(self) -> bool {
        matches!(
            self,
            Kind::Projects | Kind::Prompts | Kind::Preferences | Kind::Schedules
        )
    }
}

/// "1 project", "2 entries".
pub fn counted(count: usize, word: &str) -> String {
    match (count, word.strip_suffix('y')) {
        (1, _) => format!("1 {word}"),
        (_, Some(stem)) => format!("{count} {stem}ies"),
        _ => format!("{count} {word}s"),
    }
}
