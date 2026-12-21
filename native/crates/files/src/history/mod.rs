//! Local history: saved versions of project files, kept outside the project, and the requests the Files editor makes on them.

mod caps;
mod ops;
mod store;

pub use caps::{
    prune_entries, HistoryCaps, HistoryEntry, HistorySource, FILE_CAPS, MAX_SNAPSHOT_BYTES,
    PROJECT_MAX_BYTES,
};
pub use ops::{history_read, history_snapshot, history_target, history_versions, HistoryVersion};
pub use store::{HistoryListItem, HistoryStore, RecordOptions};
