//! What a session used on each day with each model: the rows the CSV export is built from.
use crate::agent::Agent;

/// What a session used on one day with one model.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageDetail {
    pub day: String,
    pub model: String,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

/// One session: its agent, id, folder and its rows by day and model.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDetail {
    pub agent: Agent,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    pub rows: Vec<UsageDetail>,
}
