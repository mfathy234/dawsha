//! Serializable request and reply shapes for a future database host boundary.
use crate::types::{DbColumn, DbTableList, QueryResult};
use serde_json::Value;

/// Database host operation names included in the Electron protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostOperation {
    Test,
    Databases,
    Schemas,
    Tables,
    Columns,
    Preview,
    Query,
    Explain,
    EditInfo,
    Apply,
    Close,
    CloseAll,
}
/// Request envelope; `payload` carries operation-specific fields.
#[derive(Clone, Debug, PartialEq)]
pub struct HostRequest {
    pub id: u64,
    pub operation: HostOperation,
    pub key: Option<String>,
    pub payload: Value,
}
/// Successful host data supported by this crate.
#[derive(Clone, Debug, PartialEq)]
pub enum HostData {
    Empty,
    Names(Vec<String>),
    Tables(DbTableList),
    Columns(Vec<DbColumn>),
    Query(QueryResult),
    Json(Value),
}
/// Host reply, with plain user-readable failure text.
#[derive(Clone, Debug, PartialEq)]
pub enum HostReply {
    Success { id: u64, data: HostData },
    Failure { id: u64, error: String },
}
