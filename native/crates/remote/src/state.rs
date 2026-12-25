//! What the desktop window offers to paired phones.

use serde_json::Value;

/// The window's answer when the terminal a phone types into has gone.
pub const GONE_TERMINAL: &str = "That terminal is no longer active.";
/// The window's answer when the session a phone asks about has gone.
pub const GONE_SESSION: &str = "That session is no longer running.";

/// One agent terminal as it looks now.
#[derive(Debug, Clone, PartialEq)]
pub struct TerminalScreen {
    /// Width in cells.
    pub cols: u16,
    /// Height in cells.
    pub rows: u16,
    /// Each row as text with its colour escape sequences.
    pub lines: Vec<String>,
    /// The sequence that puts the cursor where it is.
    pub cursor: String,
    /// The public facts about the terminal, merged into the first frame.
    pub info: Value,
}

/// Something a paired phone did, for the list in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// A browser was paired.
    Paired,
    /// A prompt was allowed.
    Approved,
    /// A prompt was denied.
    Denied,
    /// Text was sent to a session.
    Message,
    /// A session was interrupted.
    Interrupt,
    /// A session was started.
    SessionStarted,
    /// A session was stopped.
    SessionStopped,
    /// An action was refused.
    Blocked,
}

/// Read and control operations the desktop exposes to paired remote clients. Calls may block
/// while the window answers, so the server runs them away from its async threads.
pub trait RemoteState: Send + Sync + 'static {
    /// Returns the public state snapshot as JSON.
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value;
    /// Writes bounded input to an active agent session, refusing what would answer a prompt.
    fn write_terminal(&self, id: &str, input: &str) -> Result<(), String>;
    /// Reads one agent terminal, or None when it is gone.
    fn terminal_screen(&self, id: &str) -> Option<TerminalScreen>;
    /// Stops an active remote-managed session.
    fn stop_session(&self, id: &str) -> bool;
    /// Starts or resumes a session after the server checks session permission.
    fn start_session(&self, _request: Value) -> Result<Value, String> {
        Err("Remote session start is unavailable.".to_owned())
    }
    /// Accepts the phone's terminal size.
    fn resize_terminal(&self, _id: &str, _cols: u16, _rows: u16) -> Result<(), String> {
        Ok(())
    }
    /// Reads the chat view for a session.
    fn read_chat(&self, _id: &str, _version: Option<&str>) -> Result<Value, String> {
        Err("Remote chat is unavailable.".to_owned())
    }
    /// Sends a bounded chat message after permission checks.
    fn send_chat(&self, _id: &str, _text: &str) -> Result<Value, String> {
        Err("Remote chat is unavailable.".to_owned())
    }
    /// Lists pending phone approvals.
    fn list_approvals(&self) -> Result<Value, String> {
        Err("Remote approvals are unavailable.".to_owned())
    }
    /// Identifies the specific permission needed to answer one approval.
    fn approval_permission(&self, _id: &str) -> Result<String, String> {
        Err("That approval is no longer available.".to_owned())
    }
    /// Answers a pending phone approval.
    fn answer_approval(&self, _request: Value) -> Result<Value, String> {
        Err("Remote approvals are unavailable.".to_owned())
    }
    /// Lists the Orchestrator's runs and their open questions.
    fn list_runs(&self) -> Result<Value, String> {
        Err("The Orchestrator is unavailable.".to_owned())
    }
    /// Answers a question a run waits on.
    fn answer_question(&self, _request: Value) -> Result<Value, String> {
        Err("The Orchestrator is unavailable.".to_owned())
    }
    /// Pauses a run, or carries it on.
    fn pause_run(&self, _id: &str, _pause: bool) -> Result<Value, String> {
        Err("The Orchestrator is unavailable.".to_owned())
    }
    /// Notes what a device did; `session` names the session it acted on.
    fn record(&self, _activity: Activity, _device: &str, _session: Option<&str>) {}
}
