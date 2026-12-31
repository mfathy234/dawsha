//! Redis key types and the edit dialect for Redis values.

/// Redis value type used by the key browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RedisKind {
    String,
    Hash,
    List,
    Set,
    SortedSet,
    Stream,
    Other(String),
}

impl RedisKind {
    /// Redis spelling of this value type.
    pub fn name(&self) -> &str {
        match self {
            Self::String => "string",
            Self::Hash => "hash",
            Self::List => "list",
            Self::Set => "set",
            Self::SortedSet => "zset",
            Self::Stream => "stream",
            Self::Other(name) => name,
        }
    }

    /// Parses the spelling returned by TYPE.
    pub fn from_name(name: &str) -> Self {
        match name {
            "string" => Self::String,
            "hash" => Self::Hash,
            "list" => Self::List,
            "set" => Self::Set,
            "zset" => Self::SortedSet,
            "stream" => Self::Stream,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// Bounded metadata for one Redis key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedisKeyInfo {
    pub kind: RedisKind,
    pub ttl_ms: Option<u64>,
    pub length: u64,
}
