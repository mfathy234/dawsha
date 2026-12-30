//! Safe command plans for a second, read-only copy of an agent conversation.

use crate::agent_program::{find, AgentProgram};
use crate::missions_ui::locator::Search;
use crate::pane::Kind;

/// The information needed to open a copy of an existing conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideChatRequest {
    pub kind: Kind,
    pub session_id: Option<String>,
    pub begun: bool,
    pub folder: String,
    pub account: Option<String>,
    pub model: Option<String>,
}

/// A validated program and argument list, or a plain reason it cannot be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideChatCommand {
    pub program: String,
    pub args: Vec<String>,
    pub folder: String,
    pub account: Option<String>,
    pub model: Option<String>,
}

impl SideChatCommand {
    /// The capped Claude launch settings for the existing account-aware launcher.
    pub fn claude_opening(&self) -> crate::worktree_setup::Opening {
        crate::worktree_setup::Opening {
            capped: true,
            account: crate::worktree_setup::Account::Same(self.account.clone()),
            ..crate::worktree_setup::Opening::default()
        }
    }
}

/// The two session ids that tie a copied pane to the conversation it came from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CopyMarker {
    pub source_session_id: String,
    pub copy_session_id: String,
}

/// Plans the CLI command for a read-only conversation copy.
pub fn command(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: &Search,
) -> Result<SideChatCommand, String> {
    let Some(id) = request.session_id.as_deref() else {
        return Err("This conversation has no session id yet.".into());
    };
    if !request.begun {
        return Err("This conversation has not started yet.".into());
    }
    if !valid_session_id(id) {
        return Err("This conversation id is not valid.".into());
    }
    if request.kind == Kind::Antigravity {
        return Err("Antigravity cannot open a copy of a conversation.".into());
    }
    if request.kind == Kind::Shell {
        return Err("A shell does not have a conversation to copy.".into());
    }
    let args = match request.kind {
        Kind::Claude => vec![
            "--resume".into(),
            id.into(),
            "--fork-session".into(),
            "--permission-mode".into(),
            "plan".into(),
            "--tools".into(),
            "Read,Glob,Grep".into(),
        ],
        Kind::Codex => vec![
            "fork".into(),
            id.into(),
            "--sandbox".into(),
            "read-only".into(),
            "--ask-for-approval".into(),
            "on-request".into(),
        ],
        Kind::Antigravity | Kind::Shell => {
            return Err("This agent cannot open a copy of a conversation.".into())
        }
    };
    let mut args = args;
    if let Some(model) = request
        .model
        .as_deref()
        .filter(|model| !model.trim().is_empty())
    {
        match request.kind {
            Kind::Claude => args.extend(["--model".into(), model.into()]),
            Kind::Codex => args.extend(["--model".into(), model.into()]),
            Kind::Antigravity | Kind::Shell => {}
        }
    }
    let found: AgentProgram = find(request.kind, configured, &args, search)?;
    Ok(SideChatCommand {
        program: found.program,
        args: found.before.into_iter().chain(args).collect(),
        folder: request.folder.clone(),
        account: request.account.clone(),
        model: request.model.clone(),
    })
}

/// Session ids are passed as one argument and accept only UUID-style ASCII characters.
pub fn valid_session_id(id: &str) -> bool {
    (32..=36).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        && id.bytes().filter(|byte| *byte == b'-').count() <= 4
}

/// Turns a final answer into text for the message box. It does not submit the text.
pub fn add_to_session_text(answer: &str) -> String {
    answer.trim().to_string()
}

/// Whether a session is a copied conversation and should be excluded from personal session counts.
pub fn is_copy(session_id: &str, markers: &[CopyMarker]) -> bool {
    markers
        .iter()
        .any(|marker| marker.copy_session_id == session_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions_ui::locator::Search;
    use std::path::PathBuf;

    fn search() -> Search {
        Search {
            windows: false,
            path_dirs: Vec::<PathBuf>::new(),
            claude_dirs: Vec::new(),
            agy_dirs: Vec::new(),
        }
    }

    #[test]
    fn commands_use_fork_and_read_only_modes() {
        let base = SideChatRequest {
            kind: Kind::Claude,
            session_id: Some("12345678-1234-1234-1234-123456789abc".into()),
            begun: true,
            folder: "C:/work".into(),
            account: None,
            model: None,
        };
        let claude = command(&base, Some("C:/claude.exe"), &search()).expect("Claude command");
        assert_eq!(
            claude.args,
            [
                "--resume",
                "12345678-1234-1234-1234-123456789abc",
                "--fork-session",
                "--permission-mode",
                "plan",
                "--tools",
                "Read,Glob,Grep"
            ]
        );
        let codex = command(
            &SideChatRequest {
                kind: Kind::Codex,
                ..base
            },
            Some("C:/codex.exe"),
            &search(),
        )
        .expect("Codex command");
        assert_eq!(
            codex.args,
            [
                "fork",
                "12345678-1234-1234-1234-123456789abc",
                "--sandbox",
                "read-only",
                "--ask-for-approval",
                "on-request"
            ]
        );
    }

    #[test]
    fn refuses_missing_unstarted_and_bad_ids() {
        let request = SideChatRequest {
            kind: Kind::Codex,
            session_id: Some("bad id".into()),
            begun: true,
            folder: String::new(),
            account: None,
            model: None,
        };
        assert!(command(&request, Some("codex.exe"), &search()).is_err());
        assert!(!valid_session_id("../bad"));
        assert_eq!(add_to_session_text("  answer  "), "answer");
    }
}
