//! The environment a pane's program starts with: Dawsha's own markers, without the markers of an agent session that
//! started Dawsha itself, and the pane id the status bridge and the window refer to.

use dawsha_core::ids::SessionId;
use dawsha_core::pane_token::PaneToken;
use std::path::Path;

/// Variables a parent agent session sets for its children. They are dropped from every session Dawsha starts, so
/// Claude Code does not treat a new pane as a sub-session and stop saving its transcript.
pub const INHERITED_SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_PID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "ELECTRON_RUN_AS_NODE",
    "DAWSHA_ENV",
    "DAWSHA_PANE_ID",
    "DAWSHA_PANE_TOKEN",
    "DAWSHA_CLI",
    dawsha_winsafe::leftovers::MARK,
];

/// Tells Claude Code which config folder, and so which account, a session uses.
pub const CLAUDE_HOME_VAR: &str = "CLAUDE_CONFIG_DIR";

/// Logins Claude Code would use instead of the one in its config folder. They are dropped from a session that has its
/// own account.
pub const CLAUDE_LOGIN_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
];

/// The pane id of a session: its number in decimal.
pub fn pane_id(session: SessionId) -> String {
    session.0.to_string()
}

/// The variables a new session is started with: it runs in Dawsha, and its pane id is its session number.
pub fn pane_environment(session: SessionId) -> Vec<(String, String)> {
    vec![
        ("DAWSHA_ENV".to_string(), "1".to_string()),
        ("DAWSHA_PANE_ID".to_string(), pane_id(session)),
    ]
}

/// A new secret from the operating system's secure random source, or None when it cannot give one.
pub fn new_pane_token() -> Option<PaneToken> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(PaneToken::new(bytes))
}

/// The pane's secret and, when the `dawsha` program is in `programs`, where an agent finds it.
pub fn control_environment(token: &PaneToken, programs: Option<&Path>) -> Vec<(String, String)> {
    let mut env = vec![("DAWSHA_PANE_TOKEN".to_string(), token.hex())];
    let name = if cfg!(windows) {
        "dawsha.exe"
    } else {
        "dawsha"
    };
    if let Some(cli) = programs
        .map(|folder| folder.join(name))
        .filter(|p| p.is_file())
    {
        env.push(("DAWSHA_CLI".to_string(), cli.to_string_lossy().into_owned()));
    }
    env
}

/// What the window needs to find the agent session behind a pane: the process id (0 when unknown), the start time in
/// Unix milliseconds and the folder the session was started in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub pid: u32,
    pub started_at: u64,
    pub cwd: String,
}

/// Says whether the terminal is dark or light. Windows' console keeps the answer to a program that asks for the
/// ground colour, so agents read it from here to pick colours that can be seen.
pub fn ground_environment(ground: u32) -> (String, String) {
    let [_, r, g, b] = ground.to_be_bytes().map(u32::from);
    let light = r * 299 + g * 587 + b * 114 > 128_000;
    let value = if light { "0;15" } else { "15;0" };
    ("COLORFGBG".into(), value.into())
}
