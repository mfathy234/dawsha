//! The opened details of one MCP server: which rows are open, and the one secret value shown or copied.

use crate::mcp_service::{read_for_edit, McpLocations, Projects};
use std::collections::BTreeSet;

/// The sentence shown when a value can no longer be read; it never carries file text.
const NO_VALUE: &str = "That value could not be found.";

/// One environment variable or header of one server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretRef {
    /// The listed server's id.
    pub id: String,
    /// Whether it is a header rather than an environment variable.
    pub header: bool,
    /// The variable or header name.
    pub key: String,
}

/// A value read from an agent's file. `Debug` never prints it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// The value, for the screen or the clipboard.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("[hidden]")
    }
}

/// What happens in the details of the MCP section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpDetail {
    /// Open or close one server's details.
    Toggle(String),
    /// Check Claude Code's status again.
    Recheck,
    /// Read a value to show it.
    Show(SecretRef),
    /// Read a value to copy it, without showing it.
    Copy(SecretRef),
    /// Hide the shown value.
    Hide,
    /// The time the value of this showing stays on screen ran out.
    Expired(u64),
    /// The value was read; the flag says whether it is for the clipboard.
    Read(SecretRef, bool, Result<Secret, String>),
}

/// The open rows and the value on screen.
#[derive(Debug, Default)]
pub struct McpDetailsState {
    /// The ids of the servers whose details are open.
    pub open: BTreeSet<String>,
    /// The one value shown, until it is hidden.
    pub shown: Option<(SecretRef, Secret)>,
    /// The value last copied.
    pub copied: Option<SecretRef>,
    /// Counts showings, so an old timer hides nothing.
    pub showing: u64,
}

/// Reads one value from the file that defines the server.
pub fn read_value(
    locations: Option<&McpLocations>,
    projects: &Projects,
    target: &SecretRef,
) -> Result<Secret, String> {
    let draft = read_for_edit(locations, projects, &target.id)
        .map_err(|_| NO_VALUE.to_string())?
        .draft;
    let values = if target.header {
        draft.headers
    } else {
        draft.env
    };
    values
        .into_iter()
        .find(|(key, _)| *key == target.key)
        .map(|(_, value)| Secret(value))
        .ok_or_else(|| NO_VALUE.to_string())
}
