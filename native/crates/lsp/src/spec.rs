//! What is needed to start one language server: the command, its arguments, its workspace and its start-up options.

use crate::types::Language;
use serde_json::Value;
use std::path::PathBuf;

/// How to start one language server. The host only launches it; main works out the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerSpec {
    /// Stable key for the server, such as "typescript:/work/app". One server per key.
    pub id: String,
    pub language: Language,
    /// Shown to the user, such as "csharp-ls".
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// The workspace folder sent in `initialize`.
    pub root_path: PathBuf,
    pub initialization_options: Option<Value>,
    /// The server reports its project load as progress: show Loading until that progress ends.
    pub reports_load: bool,
    /// The server ignores documents opened before its project load ended: open them again once it has.
    pub reopen_after_load: bool,
    /// Notifications sent right after `initialized`, for servers that need the solution named.
    pub after_initialize: Vec<(String, Value)>,
}

impl ServerSpec {
    /// A spec with no extras: the command, its arguments and its folder.
    pub fn new(
        id: impl Into<String>,
        language: Language,
        label: impl Into<String>,
        command: impl Into<String>,
        args: Vec<String>,
        root: PathBuf,
    ) -> ServerSpec {
        ServerSpec {
            id: id.into(),
            language,
            label: label.into(),
            command: command.into(),
            args,
            cwd: root.clone(),
            env: Vec::new(),
            root_path: root,
            initialization_options: None,
            reports_load: false,
            reopen_after_load: false,
            after_initialize: Vec::new(),
        }
    }
}
