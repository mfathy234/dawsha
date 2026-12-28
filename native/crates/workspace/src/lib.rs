//! The git workspace behind the Files and Changes views (project files, saves, merge-base text, what a session changed) and the worktree cleanup and setup behind the session and delivery flows.

mod base;
mod compare;
mod containment;
mod devops_worktrees;
mod diff;
mod existing_branch_worktree;
mod files;
mod folder_size;
mod fsutil;
pub mod leftovers;
mod merge_back;
mod read;
mod repo_lock;
mod resolve;
mod session_worktree;
mod worktree_cleanup;
mod worktree_detach;
mod worktree_environment;
mod worktree_folder;
mod worktree_format;
mod worktree_git;
mod worktree_health;
mod worktree_ignored;
mod worktree_include;
mod worktree_inspect;
mod worktree_links;
mod worktree_list;
mod worktree_names;
mod worktree_paths;
mod worktree_plan;
mod worktree_plural;
mod worktree_roots;
mod worktree_safe_remove;
mod worktree_setup_command;
mod worktree_setup_detect;
mod worktree_setup_pending;
mod worktree_setup_scan;
mod worktree_store;
mod write;

pub use base::{file_against_base, merge_base, AgainstBase, BaseReason};
pub use compare::{
    compare_sides, compare_status, create_compare_worktrees, probe_repo, CompareSide, RepoProbe,
    SideStatus,
};
pub use containment::contains_project_path;
pub use devops_worktrees::{
    delivery_worktree, DeliveryProvider, DeliveryRequest, DeliverySource, PullRequestHead,
    WorkItemTitle,
};
pub use diff::{file_diff_since, MAX_DIFF_CHARS};
pub use existing_branch_worktree::{
    create_existing_branch_worktree, list_existing_branches, ExistingBranch,
};
pub use files::{project_files, ProjectFiles, MAX_LISTED};
pub use folder_size::{folder_size, FolderSize};
pub use merge_back::{
    merge_overview, merge_refusal, merge_worktree, remove_merged_worktree, MergeFile, MergeOverview,
};
pub use read::{
    read_project_file, read_project_head, ProjectText, Unreadable, MAX_EDIT_BYTES, MAX_READ_BYTES,
};
pub use repo_lock::{try_lock_repo, RepoLock, REPO_BUSY};
pub use resolve::{
    resolve_project_file, resolve_project_path, MissingFile, ResolveError, ResolvedFile,
};
pub use session_worktree::{create_session_worktree, SessionStart, SessionWorktree};
pub use worktree_cleanup::{
    count_cleanup, list_cleanup, run_cleanup, CleanupFailure, CleanupList, CleanupOutcome,
    CleanupRequest, ListOptions,
};
pub use worktree_environment::{
    copy_worktree_environment, inspect_worktree_setup, is_path_inside, save_worktree_setup,
    CopyOutcome, SetupInspection, MAX_COPY_BYTES,
};
pub use worktree_folder::{remove_worktree, remove_worktree_folder, WorktreeRemoval};
pub use worktree_format::{
    candidate_detail, format_age, format_size, nudge_text, should_offer_cleanup, NUDGE_OVER,
};
pub use worktree_health::{
    badges_of, initial_ticks, is_removable, is_risky, is_safe, risk_reasons, ticked_all, toggled,
    visible_candidates, Badge, BadgeTone, CleanupCandidate, WorktreeFilter,
};
pub use worktree_ignored::{ignored_data, ignored_files};
pub use worktree_include::{
    is_worktree_local_path, matches_worktree_include, parse_worktree_include, suggest_local_files,
    WORKTREE_SKIP_DIRS,
};
pub use worktree_inspect::{default_bases, inspect_worktree, refresh_remotes, InspectContext};
pub use worktree_links::{detach_links, scan_links, unlink_all, LinkScan};
pub use worktree_list::{
    leftover_worktrees, linked_worktrees, parse_worktree_list, ListedWorktree,
};
pub use worktree_names::{
    is_compare_branch, is_compare_worktree, is_own_branch, is_own_worktree, is_preset_branch,
    is_preset_worktree, is_short_id, preset_worktree_names, work_item_branch_label,
};
pub use worktree_plan::{
    branch_label, branch_option_label, cleanup_plan, cleanup_title, confirm_removal_body,
    confirm_removal_title, confirm_risks_body, confirm_risks_label, remove_label, CleanupItem,
    CleanupPlan, RISKY_REMOVAL_NOTE, SAFE_REMOVAL_NOTE,
};
pub use worktree_roots::MainCheckouts;
pub use worktree_safe_remove::{remove_worktree_safely, SafeRemoveRequest};
pub use worktree_setup_command::{create_setup_command, SetupCommand};
pub use worktree_setup_detect::{detect_setup_commands, DetectedCommand, SetupFile};
pub use worktree_setup_pending::{
    sanitize_pending_worktrees, PendingSetupLaunch, PendingWorktreeSetup, PendingWorktrees,
    PersistPending,
};
pub use worktree_setup_scan::setup_files;
pub use worktree_store::WorktreeStore;
pub use write::{write_project_file, SaveError};
