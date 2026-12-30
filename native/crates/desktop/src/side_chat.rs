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

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedMarkers {
    version: u64,
    markers: Vec<CopyMarker>,
}

/// Where copied conversation markers are kept between app runs.
pub fn marker_path() -> std::path::PathBuf {
    dawsha_supervisor::paths::data_dir().join("side-chat-copies.json")
}

/// Reads saved markers, keeping damaged or newer data aside before returning an error.
pub fn load_markers(path: &std::path::Path) -> Result<Vec<CopyMarker>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read copy markers: {error}")),
    };
    let saved: SavedMarkers = serde_json::from_slice(&bytes).map_err(|_| preserve_markers(path))?;
    if saved.version != 1 {
        return Err(preserve_markers(path));
    }
    Ok(saved.markers)
}

/// Saves known copies without replacing a damaged marker file.
pub fn save_markers(path: &std::path::Path, markers: &[CopyMarker]) -> Result<(), String> {
    if !dawsha_core::local_path::is_local(path) || !dawsha_core::local_path::stays_local(path) {
        return Err("The copy marker file must be local.".into());
    }
    if path.exists() {
        load_markers(path)?;
    }
    let saved = SavedMarkers {
        version: 1,
        markers: markers.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not save copy markers: {error}"))?;
    }
    dawsha_store::write_atomic(path, &bytes)
        .map_err(|error| format!("Could not save copy markers: {error}"))
}

fn preserve_markers(path: &std::path::Path) -> String {
    let mut suffix = 0_u32;
    loop {
        let base = path.file_name().unwrap_or_default().to_string_lossy();
        let name = if suffix == 0 {
            format!("{base}.damaged")
        } else {
            format!("{base}.damaged-{suffix}")
        };
        let aside = path.with_file_name(name);
        if aside.exists() {
            suffix = suffix.saturating_add(1);
            continue;
        }
        return match std::fs::rename(path, aside) {
            Ok(()) => "The saved copy markers were damaged or newer and were kept aside.".into(),
            Err(_) => {
                "The saved copy markers were damaged or newer and could not be kept aside.".into()
            }
        };
    }
}

/// Plans the CLI command for a read-only conversation copy.
pub fn command(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: &Search,
) -> Result<SideChatCommand, String> {
    command_at(request, configured, search, &marker_path())
}

/// Plans a copy and saves its marker at the supplied local path before the caller starts it.
pub fn command_at(
    request: &SideChatRequest,
    configured: Option<&str>,
    search: &Search,
    markers_file: &std::path::Path,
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
    let folder = std::path::Path::new(&request.folder);
    if !dawsha_core::local_path::is_local(folder)
        || !dawsha_core::local_path::stays_local(folder)
        || !folder.is_dir()
    {
        return Err("The conversation folder is not a local folder that is still there.".into());
    }
    if request.kind == Kind::Antigravity {
        return Err("Antigravity cannot open a copy of a conversation.".into());
    }
    if request.kind == Kind::Shell {
        return Err("A shell does not have a conversation to copy.".into());
    }
    let (args, copy_id) = command_args(request.kind, id, request.model.as_deref())?;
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
    let make = |state: std::collections::hash_map::RandomState, salt| {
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
        let claude = command_at(&base, Some("C:/claude.exe"), &search(), &marker_file)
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
        let codex = command_at(
            &SideChatRequest {
                kind: Kind::Codex,
                ..base
            },
            Some("C:/codex.exe"),
            &search(),
            &marker_file,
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
                "never"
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
        assert!(command(&request, Some("codex.exe"), &search()).is_err());
        assert!(!valid_session_id("../bad"));
        assert_eq!(add_to_session_text("  answer  "), "answer");
    }
}
