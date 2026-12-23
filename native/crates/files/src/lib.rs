//! The file side of the Files editor: explorer listing and file operations, file watching, local history, `.editorconfig` rules,
//! find and replace in files, and the three-way merge of a file changed on disk. Every function takes the project root and refuses paths outside it.

mod diff3;
mod editor_config;
mod entry_name;
mod explorer_list;
mod explorer_ops;
mod folder_key;
mod git_run;
mod history;
mod line_diff;
mod preview;
mod replace;
mod search;
mod watch;
mod watch_backoff;

pub use diff3::{
    all_resolved, conflict_count, diff3_lines, diff3_merge, merged_text, resolution_lines,
    MergeChunk, MergeResult, Resolution,
};
pub use editor_config::{
    editor_config, save_with_rules, EditorConfigRules, EndOfLine, IndentStyle,
};
pub use entry_name::{entry_name_error, join_path, move_error, name_of, parent_of};
pub use explorer_list::{
    cap_paths, list_project, probe_paths, ExplorerListing, ProbeEntry, IGNORED_MAX, LIST_MAX_BYTES,
    PROBE_MAX_PATHS,
};
pub use explorer_ops::{
    checkout_root, create_entry, describe, existing_entry, move_entry, parts_of, EntryKind, OpError,
};
pub use folder_key::normalize_folder;
pub use history::{
    history_read, history_snapshot, history_target, history_versions, prune_entries, HistoryCaps,
    HistoryEntry, HistoryListItem, HistorySource, HistoryStore, HistoryVersion, RecordOptions,
    FILE_CAPS, MAX_SNAPSHOT_BYTES, PROJECT_MAX_BYTES,
};
pub use line_diff::{detect_eol, diff_hunks, split_lines, LineHunk};
pub use preview::{
    markdown_blocks, preview_file, MarkdownBlock, MarkdownSpan, MarkdownStyle, PreviewKind,
    PreviewState, IMAGE_PREVIEW_MAX_BYTES, PREVIEW_MAX_BYTES,
};
pub use replace::{line_edits, replace_preview, PreviewFile, ReplacePreview, TextEdit};
pub use search::{
    include_patterns, is_catastrophic, matcher_for, matches_include, search_files,
    search_text_until, snippet, split_include, validate_search, SearchEngine, SearchFile,
    SearchMatch, SearchRequest, SearchResult, MAX_MATCHES, MAX_PER_FILE, SEARCH_BUDGET,
};
pub use watch::{
    watch_project, ChangeFn, ErrorFn, ProjectWatch, WatchRegistry, DEBOUNCE, MAX_PENDING,
};
pub use watch_backoff::{next_delay, start_poll_loop, PollLoop, HIDDEN_POLL_MS};
