//! Search over the words of every chat: a small local index of what the person and the agents said, kept up to date
//! from the agents' logs by reading only what each log gained, and searched without opening any log.

pub mod fold;
mod query;
mod read;
mod store;
mod update;

pub use query::{context, recent, search, Filter, Found, Hit, Line};
pub use store::{open, remove, Limits};
pub use update::{refresh, sources, update_from, Refresh, Source};

/// What reading or writing the index can fail with.
pub type Error = rusqlite::Error;
