//! The git workspace behind the Files and Changes views: project files, saves, merge-base text and what a session changed.

mod base;
mod containment;
mod diff;
mod files;
mod fsutil;
mod paths;
mod read;
mod resolve;
mod write;

pub use base::{file_against_base, merge_base, AgainstBase, BaseReason};
pub use containment::contains_project_path;
pub use diff::{file_diff_since, MAX_DIFF_CHARS};
pub use files::{project_files, ProjectFiles, MAX_LISTED};
pub use read::{
    read_project_file, read_project_head, ProjectText, Unreadable, MAX_EDIT_BYTES, MAX_READ_BYTES,
};
pub use resolve::{
    resolve_project_file, resolve_project_path, MissingFile, ResolveError, ResolvedFile,
};
pub use write::{write_project_file, SaveError};
