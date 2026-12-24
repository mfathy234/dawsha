//! Profiles running .NET apps: counters, call-tree traces, heap snapshots and their diffs, through the dotnet diagnostics tools.

pub mod backend;
pub mod counters;
pub mod gcdump;
pub mod host;
pub mod ipc;
pub mod model;
pub mod pattern;
pub mod service;
pub mod source;
pub mod speedscope;
pub mod trace_file;
