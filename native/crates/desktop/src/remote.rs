//! Typed, bounded requests from remote server workers to the window thread.

use dawsha_remote::{Activity, Envelope, Mailbox, RemoteState, TerminalScreen, NO_ANSWER};
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::LogRequest;
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_SNAPSHOT_SESSIONS: usize = 128;
const MAX_REMOTE_PROJECTS: usize = 32;
const MAX_PROJECT_SESSIONS: usize = 15;

/// A pending remote start awaiting the matching supervisor snapshot.
pub struct PendingStart {
    /// Agent kind requested by the paired phone.
    pub kind: crate::pane::Kind,
    /// Configured project folder passed to the supervisor.
    pub folder: String,
    /// Reply channel owned by the originating request.
    pub reply: Sender<Result<RemoteReply, String>>,
    /// The request deadline, so a late snapshot cannot answer an expired request.
    pub deadline: Instant,
}

/// A phone denial waiting for the prompt to clear before sending its reason.
pub struct PendingApprovalAnswer {
    /// Session whose prompt was denied.
    pub session: dawsha_core::ids::SessionId,
    /// Stable prompt signature used to detect replacement prompts.
    pub original_tail: String,
    /// Sanitized reason to send after the denial clears.
    pub reason: String,
    /// Request deadline.
    pub deadline: Instant,
    /// Time the reason was sent, before the final prompt check and Enter.
    pub reason_sent_at: Option<Instant>,
    /// The originating remote request reply channel.
    pub reply: Sender<Result<RemoteReply, String>>,
    /// Device label for approval history.
    pub device: String,
    /// Prompt card details for approval history.
    pub summary: String,
    /// Prompt kind for approval history.
    pub kind: String,
    /// Agent label for approval history.
    pub agent: String,
    /// Project label for approval history.
    pub project_name: String,
}

/// A chat message typed into a session, waiting a moment before Enter is pressed.
pub struct PendingChatSend {
    /// The session holding the typed text.
    pub session: dawsha_core::ids::SessionId,
    /// When Enter is due.
    pub at: Instant,
    /// The request deadline; Enter is never pressed after it.
    pub deadline: Instant,
    /// The originating remote request reply channel.
    pub reply: Sender<Result<RemoteReply, String>>,
}

/// A request that the window thread can answer from its current state.
#[derive(Debug)]
pub enum RemoteRequest {
    /// Builds a bounded public snapshot for the paired phone.
    Snapshot {
        device_id: String,
        device_name: String,
        permissions: Value,
    },
    /// Sends terminal input to an existing session.
    WriteTerminal { id: String, input: String },
    /// Reads one terminal's screen with its colours.
    TerminalOutput { id: String },
    /// Notes something a device did.
    Activity {
        activity: Activity,
        device: String,
        session: Option<String>,
    },
    /// Stops an active session.
    StopSession { id: String },
    /// Lists sessions for the phone workspace.
    ListSessions,
    /// Starts a configured remote session.
    StartSession { request: Value },
    /// Starts a saved session after its transcript was checked off the window thread.
    StartSessionVerified {
        request: Value,
        folder: String,
        available: bool,
        deadline: Instant,
    },
    /// Resizes an existing terminal.
    ResizeTerminal { id: String, cols: u16, rows: u16 },
    /// Reads chat for a session.
    ReadChat { id: String, version: Option<String> },
    /// Sends a message to a session.
    SendChat { id: String, text: String },
    /// Lists pending approvals.
    ListApprovals,
    /// Determines the permission needed to answer one pending approval.
    ApprovalPermission { id: String },
    /// Answers a pending approval.
    AnswerApproval { request: Value },
    /// Lists the Orchestrator's runs.
    ListRuns,
    /// Answers a question a run waits on.
    AnswerQuestion { request: Value },
    /// Pauses a run, or carries it on.
    PauseRun { id: String, pause: bool },
}

/// A typed response from the window thread.
#[derive(Debug, Clone, PartialEq)]
pub enum RemoteReply {
    /// JSON response data.
    Json(Value),
    /// A short text answer.
    Text(String),
    /// One terminal's screen.
    Screen(TerminalScreen),
    /// Whether a requested session was stopped.
    Bool(bool),
    /// The request succeeded without response data.
    Unit,
}

/// One request and its one shot reply channel.
pub type RemoteEnvelope = Envelope<RemoteRequest, RemoteReply>;

/// Request sender held by the server without access to the application state.
#[derive(Clone)]
pub struct RemoteBridge {
    mailbox: Mailbox<RemoteRequest, RemoteReply>,
}

impl RemoteBridge {
    /// Creates a bridge and its window-owned request receiver.
    pub fn new() -> (Self, Receiver<RemoteEnvelope>) {
        Self::with_timeout(REQUEST_TIMEOUT)
    }

    /// Creates a bridge with an explicit timeout, primarily for tests.
    pub fn with_timeout(timeout: Duration) -> (Self, Receiver<RemoteEnvelope>) {
        let (mailbox, receiver) = Mailbox::new(timeout);
        (Self { mailbox }, receiver)
    }

    /// Sends one typed request and waits for the window's bounded response.
    pub fn request(&self, request: RemoteRequest) -> Result<RemoteReply, String> {
        self.mailbox.request(request)
    }

    /// Queues a follow-up operation for the window thread without waiting on it.
    pub fn enqueue(
        &self,
        request: RemoteRequest,
        reply: Sender<Result<RemoteReply, String>>,
        deadline: Instant,
    ) -> Result<(), String> {
        self.mailbox.post(request, reply, deadline)
    }
}

impl RemoteState for RemoteBridge {
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value {
        match self.request(RemoteRequest::Snapshot {
            device_id: device_id.to_owned(),
            device_name: device_name.to_owned(),
            permissions,
        }) {
            Ok(RemoteReply::Json(value)) => value,
            Ok(_) => json!({"error":"The remote snapshot response was invalid."}),
            Err(message) => json!({"error":message}),
        }
    }

    fn write_terminal(&self, id: &str, input: &str) -> Result<(), String> {
        match self.request(RemoteRequest::WriteTerminal {
            id: id.to_owned(),
            input: input.to_owned(),
        })? {
            RemoteReply::Unit => Ok(()),
            _ => Err("The terminal input response was invalid.".to_owned()),
        }
    }

    fn terminal_screen(&self, id: &str) -> Option<TerminalScreen> {
        match self
            .request(RemoteRequest::TerminalOutput { id: id.to_owned() })
            .ok()?
        {
            RemoteReply::Screen(screen) => Some(screen),
            _ => None,
        }
    }

    fn stop_session(&self, id: &str) -> bool {
        matches!(
            self.request(RemoteRequest::StopSession { id: id.to_owned() }),
            Ok(RemoteReply::Bool(true))
        )
    }

    fn start_session(&self, request: Value) -> Result<Value, String> {
        self.json(RemoteRequest::StartSession { request })
    }
    fn resize_terminal(&self, _id: &str, _cols: u16, _rows: u16) -> Result<(), String> {
        // Dawsha 1 accepts the phone's mirrored size but keeps the desktop PTY dimensions.
        Ok(())
    }
    fn read_chat(&self, id: &str, version: Option<&str>) -> Result<Value, String> {
        self.json(RemoteRequest::ReadChat {
            id: id.to_owned(),
            version: version.map(str::to_owned),
        })
    }
    fn send_chat(&self, id: &str, text: &str) -> Result<Value, String> {
        self.json(RemoteRequest::SendChat {
            id: id.to_owned(),
            text: text.to_owned(),
        })
    }
    fn list_approvals(&self) -> Result<Value, String> {
        self.json(RemoteRequest::ListApprovals)
    }
    fn approval_permission(&self, id: &str) -> Result<String, String> {
        match self.request(RemoteRequest::ApprovalPermission { id: id.to_owned() })? {
            RemoteReply::Text(permission) => Ok(permission),
            _ => Err("The approval permission response was invalid.".to_owned()),
        }
    }
    fn answer_approval(&self, request: Value) -> Result<Value, String> {
        self.json(RemoteRequest::AnswerApproval { request })
    }
    fn list_runs(&self) -> Result<Value, String> {
        self.json(RemoteRequest::ListRuns)
    }
    fn answer_question(&self, request: Value) -> Result<Value, String> {
        self.json(RemoteRequest::AnswerQuestion { request })
    }
    fn pause_run(&self, id: &str, pause: bool) -> Result<Value, String> {
        self.json(RemoteRequest::PauseRun {
            id: id.to_owned(),
            pause,
        })
    }
    fn record(&self, activity: Activity, device: &str, session: Option<&str>) {
        // Nothing waits for the answer, so a slow window never slows the phone down.
        let (reply, _) = mpsc::channel();
        let request = RemoteRequest::Activity {
            activity,
            device: device.to_owned(),
            session: session.map(str::to_owned),
        };
        let _ = self.enqueue(request, reply, self.mailbox.deadline());
    }
}

impl RemoteBridge {
    fn json(&self, request: RemoteRequest) -> Result<Value, String> {
        match self.request(request)? {
            RemoteReply::Json(value) => Ok(value),
            _ => Err("The remote response was invalid.".to_owned()),
        }
    }
}

/// Creates the server-facing trait object from a request bridge.
pub fn state(bridge: RemoteBridge) -> Arc<dyn RemoteState> {
    Arc::new(bridge)
}

mod activity;
mod answer;
mod approval;
mod chat;
mod screen;
mod session;

pub use activity::{describe, ActivityEntry};
pub use answer::answer;
pub use approval::{advance_approval_answers, screen_changed};
use approval::{answer_approval, approval_permission, approvals_payload};
pub use chat::advance_chat_sends;
use chat::{chat_payload, send_chat};
pub use screen::session_tail;
use screen::{terminal_screen, write_input};
use session::{
    active_sessions_json, project_folders, remote_projects, saved_session_exists, with_sessions,
};
pub use session::{configured_folder, expire_starts, project_id, session_started};
