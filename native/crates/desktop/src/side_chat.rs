//! Safe command plans for a second, read-only copy of an agent conversation.

use crate::agent_program::{find, AgentProgram};
use crate::missions_ui::locator::Search;
use crate::pane::Kind;
use std::path::{Path, PathBuf};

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
    pub marker: Option<CopyMarker>,
}

impl SideChatCommand {
    /// The capped Claude launch settings for the existing account-aware launcher.
    pub fn claude_opening(&self) -> crate::worktree_setup::Opening {
        crate::worktree_setup::Opening {
            capped: true,
            read_only: true,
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

pub mod codex;
pub mod markers;
pub use codex::{
    check_codex_mcp_background, check_codex_mcp_for, codex_copy_id, codex_mcp_all_disabled,
    codex_mcp_disable_args, save_codex_copy, CodexMcpOff,
};
pub use markers::{is_copy, load_markers, marker_path, save_markers};

/// Plans the CLI command for a read-only conversation copy.
pub fn command(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: &Search,
    codex_mcp_off: Option<&CodexMcpOff>,
) -> Result<SideChatCommand, String> {
    command_at(request, configured, search, &marker_path(), codex_mcp_off)
}

/// Plans a copy and saves its marker at the supplied local path before the caller starts it.
pub fn command_at(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: &Search,
    markers_file: &std::path::Path,
    codex_mcp_off: Option<&CodexMcpOff>,
) -> Result<SideChatCommand, String> {
    let id = validate_request(request, codex_mcp_off)?;
    let (mut args, copy_id) = command_args(request.kind, id, request.model.as_deref())?;
    if let Some(checked) = codex_mcp_off {
        if request.kind == Kind::Codex {
            let fork = args
                .iter()
                .position(|arg| arg == "fork")
                .ok_or_else(|| "The Codex copy command is missing its fork action.".to_string())?;
            args.splice(fork..fork, checked.args().iter().cloned());
        }
    }
    let found: AgentProgram = find(request.kind, configured, &args, search)?;
    let marker = copy_id.map(|copy_session_id| CopyMarker {
        source_session_id: id.to_string(),
        copy_session_id,
    });
    if let Some(marker) = &marker {
        let mut markers = load_markers(markers_file)?;
        markers.push(marker.clone());
        save_markers(markers_file, &markers)?;
    }
    Ok(SideChatCommand {
        program: found.program,
        args: found.before.into_iter().chain(args).collect(),
        folder: request.folder.clone(),
        account: request.account.clone(),
        model: request.model.clone(),
        marker,
    })
}

fn validate_request<'a>(
    request: &'a SideChatRequest,
    codex_mcp_off: Option<&CodexMcpOff>,
) -> Result<&'a str, String> {
    let Some(id) = request.session_id.as_deref() else {
        return Err("This conversation has no session id yet.".into());
    };
    if !request.begun {
        return Err("This conversation has not started yet.".into());
    }
    if !valid_session_id(id) {
        return Err("This conversation id is not valid.".into());
    }
    let folder = Path::new(&request.folder);
    if !dawsha_core::local_path::is_local(folder)
        || !dawsha_core::local_path::stays_local(folder)
        || !folder.is_dir()
    {
        return Err("The conversation folder is not a local folder that is still there.".into());
    }
    match request.kind {
        Kind::Antigravity => return Err("Antigravity cannot open a copy of a conversation.".into()),
        Kind::Shell => return Err("A shell does not have a conversation to copy.".into()),
        Kind::Codex if codex_mcp_off.is_none() => {
            return Err("Codex MCP servers must be checked before opening a side chat.".into());
        }
        Kind::Claude | Kind::Codex => {}
    }
    Ok(id)
}

/// Checks Codex first, then builds a copy command; a failed check leaves no launch command.
pub async fn checked_command_at(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: Search,
    home: PathBuf,
    markers_file: &Path,
) -> Result<SideChatCommand, String> {
    let checked = if request.kind == Kind::Codex {
        Some(check_codex_mcp_for(configured, search.clone(), home, &request.folder).await?)
    } else {
        None
    };
    command_at(request, configured, &search, markers_file, checked.as_ref())
}

fn command_args(
    kind: Kind,
    session_id: &str,
    model: Option<&str>,
) -> Result<(Vec<String>, Option<String>), String> {
    let copy_id = (kind == Kind::Claude).then(new_copy_id);
    let mut args = match kind {
        Kind::Claude => vec![
            "--resume".into(),
            session_id.into(),
            "--fork-session".into(),
            "--session-id".into(),
            copy_id.clone().unwrap_or_default(),
            "--permission-mode".into(),
            "plan".into(),
            "--tools".into(),
            "Read,Glob,Grep".into(),
            "--restricted".into(),
            "--strict-mcp-config".into(),
        ],
        Kind::Codex => vec![
            "--disable".into(),
            "plugins".into(),
            "--disable".into(),
            "apps".into(),
            "fork".into(),
            session_id.into(),
            "--sandbox".into(),
            "read-only".into(),
            "--ask-for-approval".into(),
            "never".into(),
        ],
        Kind::Antigravity | Kind::Shell => {
            return Err("This agent cannot open a copy of a conversation.".into())
        }
    };
    if let Some(model) = model.filter(|model| !model.trim().is_empty()) {
        if !dawsha_models::valid_id(model) {
            return Err("That model id is not valid.".into());
        }
        match kind {
            Kind::Claude => args.extend(["--model".into(), model.into()]),
            Kind::Codex => args.extend(["--model".into(), model.into()]),
            Kind::Antigravity | Kind::Shell => {}
        }
    }
    Ok((args, copy_id))
}

fn new_copy_id() -> String {
    use std::hash::{BuildHasher, Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let seed = NEXT.fetch_add(1, Ordering::Relaxed);
    let make = |state: std::collections::hash_map::RandomState, salt: u8| {
        let mut hasher = state.build_hasher();
        std::time::SystemTime::now().hash(&mut hasher);
        std::process::id().hash(&mut hasher);
        seed.hash(&mut hasher);
        salt.hash(&mut hasher);
        hasher.finish()
    };
    let mut bytes = [0_u8; 16];
    bytes[..8]
        .copy_from_slice(&make(std::collections::hash_map::RandomState::new(), 0_u8).to_be_bytes());
    bytes[8..]
        .copy_from_slice(&make(std::collections::hash_map::RandomState::new(), 1_u8).to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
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
        let marker_file = std::env::temp_dir().join(format!(
            "dawsha-side-chat-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let base = SideChatRequest {
            kind: Kind::Claude,
            session_id: Some("12345678-1234-1234-1234-123456789abc".into()),
            begun: true,
            folder: std::env::temp_dir().to_string_lossy().into_owned(),
            account: None,
            model: None,
        };
        let claude = command_at(&base, Some("C:/claude.exe"), &search(), &marker_file, None)
            .expect("Claude command");
        assert_eq!(
            claude.args,
            [
                "--resume",
                "12345678-1234-1234-1234-123456789abc",
                "--fork-session",
                "--session-id",
                claude
                    .marker
                    .as_ref()
                    .expect("Claude marker")
                    .copy_session_id
                    .as_str(),
                "--permission-mode",
                "plan",
                "--tools",
                "Read,Glob,Grep",
                "--restricted",
                "--strict-mcp-config"
            ]
        );
        assert_eq!(load_markers(&marker_file).expect("saved marker").len(), 1);
        let _ = std::fs::remove_file(marker_file);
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
        assert!(command(&request, Some("codex.exe"), &search(), None).is_err());
        assert!(!valid_session_id("../bad"));
        assert_eq!(add_to_session_text("  answer  "), "answer");
    }

    #[test]
    fn codex_copy_requires_a_completed_mcp_check() {
        let markers = std::env::temp_dir().join(format!(
            "dawsha-side-chat-codex-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let request = SideChatRequest {
            kind: Kind::Codex,
            session_id: Some("12345678-1234-1234-1234-123456789abc".into()),
            begun: true,
            folder: std::env::temp_dir().to_string_lossy().into_owned(),
            account: None,
            model: None,
        };
        let error = command_at(&request, Some("codex.exe"), &search(), &markers, None)
            .expect_err("Codex must pass the MCP check before a copy starts");
        assert!(error.contains("Codex MCP servers must be checked"));
        assert!(!markers.exists());
    }

    #[test]
    fn codex_mcp_args_disable_only_safe_enabled_names() {
        let output =
            r#"[{"name":"local_mcp","enabled":true},{"name":"off-server","enabled":false}]"#;
        assert_eq!(
            codex_mcp_disable_args(output).expect("safe MCP config"),
            ["-c", "mcp_servers.local_mcp.enabled=false"]
        );
        assert!(codex_mcp_disable_args(r#"[{"name":"odd.name","enabled":true}]"#).is_err());
        assert!(codex_mcp_all_disabled(r#"[{"name":"local_mcp","enabled":true}]"#).is_err());
        assert!(codex_mcp_all_disabled(r#"[{"name":"local_mcp","enabled":false}]"#).is_ok());
    }

    #[test]
    fn codex_copy_discovery_ignores_a_persons_earlier_fork() {
        use std::fs;
        let root = std::env::temp_dir().join(format!(
            "dawsha-side-copy-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let sessions = root.join("sessions").join("2026").join("12").join("31");
        fs::create_dir_all(&sessions).expect("made-up sessions folder");
        let source = "12345678-1234-1234-1234-123456789abc";
        let own = "22345678-1234-1234-1234-123456789abc";
        let person = "32345678-1234-1234-1234-123456789abc";
        let later = "42345678-1234-1234-1234-123456789abc";
        let launched = SystemTime::now();
        let launch_time = chrono::DateTime::<chrono::Utc>::from(launched);
        let write_rollout = |id: &str, timestamp: &str| {
            let path = sessions.join(format!("rollout-2026-12-31-{id}.jsonl"));
            fs::write(
                path,
                serde_json::json!({
                    "type": "session_meta",
                    "payload": {
                        "id": id,
                        "cwd": "C:\\made-up\\work",
                        "timestamp": timestamp,
                        "forked_from_id": source
                    }
                })
                .to_string(),
            )
            .expect("made-up rollout");
        };
        write_rollout(
            person,
            &(launch_time - chrono::Duration::seconds(1)).to_rfc3339(),
        );
        write_rollout(
            own,
            &(launch_time + chrono::Duration::seconds(1)).to_rfc3339(),
        );
        write_rollout(
            later,
            &(launch_time + chrono::Duration::seconds(2)).to_rfc3339(),
        );
        assert_eq!(
            codex_copy_id(&root, source, "C:/made-up/work", launched).as_deref(),
            Some(own)
        );
        let _ = fs::remove_dir_all(root);
    }
}
