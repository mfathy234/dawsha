//! What an agent in a pane may do with the HTTP workspace, as Electron's `HttpAgentBridge` allows it: the pane proves
//! who it is, only the workspace of the folder it runs in is reached, requests that need it wait for the person, and
//! every answer is masked and capped.

mod args;
mod checks;
pub use checks::failure_code;
mod mask;
mod resolve;
mod runner;
mod secrets;
mod send;

use args::{collection_paths, short, Kind};
use resolve::{by_id, rows, text};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub use mask::Mask;

/// Electron's refusal while agent access is off.
pub const ACCESS_OFF: &str = "HTTP agent access is off in Settings > HTTP.";
/// The largest reply an agent can be given.
pub const REPLY_MAX: usize = 1024 * 1024;
const DATA_FILE_MAX: u64 = 2 * 1024 * 1024;

/// Electron's `agentAccess`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentAccess {
    Off,
    AskWrites,
    AskAll,
    #[default]
    NeverAsk,
}

impl AgentAccess {
    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::AskWrites => "ask-writes",
            Self::AskAll => "ask-all",
            Self::NeverAsk => "never-ask",
        }
    }

    /// Reads a saved word.
    pub fn from_id(id: &str) -> Option<Self> {
        [Self::Off, Self::AskWrites, Self::AskAll, Self::NeverAsk]
            .into_iter()
            .find(|access| access.id() == id)
    }
}

/// The settings a request is judged by, as they are now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSettings {
    pub access: AgentAccess,
    /// Environment ids where writes of saved requests do not ask.
    pub trusted: Vec<String>,
    pub body_cap: usize,
    /// How many sent requests are kept.
    pub history_limit: usize,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            access: AgentAccess::default(),
            trusted: Vec::new(),
            body_cap: 10 * 1024 * 1024,
            history_limit: 500,
        }
    }
}

/// Who holds a pane secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneIdentity {
    pub pane_id: String,
    pub agent: String,
    pub cwd: String,
}

/// Exactly what the person is shown, already masked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub pane_id: String,
    pub agent: String,
    pub project: String,
    pub environment_id: Option<String>,
    pub environment_name: String,
    pub method: String,
    pub url: String,
    pub body_preview: String,
    pub request_name: Option<String>,
}

/// What the bridge needs from the window. Calls may block; none is made on the window's thread.
pub trait AgentHost: Send + Sync + 'static {
    /// The pane holding this secret, if it is still live.
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity>;
    fn settings(&self) -> AgentSettings;
    /// The workspace of a project folder, with this machine's values and secrets filled in.
    fn load_workspace(&self, project: &str) -> Result<Value, String>;
    fn active_environment(&self, project: &str) -> Option<String>;
    /// Waits for Allow or Deny. No answer is a Deny.
    fn approve(&self, approval: Approval) -> bool;
    /// Set when the pane closes or access is turned off.
    fn cancel_flag(&self, pane_id: &str) -> Arc<AtomicBool>;
    /// The cookie jar of a project folder.
    fn cookies(&self, _project: &str) -> Vec<crate::Cookie> {
        Vec::new()
    }
    /// Keeps what a request changed in the jar.
    fn keep_cookies(&self, _project: &str, _before: &[crate::Cookie], _after: &[crate::Cookie]) {}
    /// Keeps a masked history entry.
    fn record(&self, project: &str, entry: Value);
    /// Keeps a finished collection run, already masked, among the past runs.
    fn record_run(&self, _project: &str, _record: Value) {}
    /// The mock servers of this project.
    fn mocks(&self, project: &str, workspace: &Value) -> Vec<Value>;
    fn set_mock(&self, project: &str, id: &str, start: bool) -> Result<Value, String>;
}

#[derive(Debug)]
struct Fail {
    code: String,
    message: String,
}

fn fail(code: &str, message: impl Into<String>) -> Fail {
    Fail {
        code: code.into(),
        message: message.into(),
    }
}

/// The pane a command came from and the folder it was checked to run in.
#[derive(Debug, Clone)]
struct Caller {
    pane_id: String,
    agent: String,
    /// The folder as the pane was started in it.
    project: String,
    /// The same folder with links resolved.
    root: PathBuf,
}

/// The pane's secret as a request carries it.
struct Secret<'a> {
    id: &'a str,
    token: &'a str,
}

#[derive(Default)]
struct Memory {
    taken: HashMap<(String, bool), VecDeque<Instant>>,
    last: HashMap<String, VecDeque<Value>>,
    runs: HashMap<String, usize>,
}

/// The reply to one command: whether it worked and the JSON text the agent reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub ok: bool,
    pub out: String,
}

/// One per window.
pub struct HttpAgentBridge<H: AgentHost> {
    host: H,
    memory: Mutex<Memory>,
}

impl<H: AgentHost> HttpAgentBridge<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            memory: Mutex::new(Memory::default()),
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets a closed pane's limits and responses.
    pub fn forget_pane(&self, pane_id: &str) {
        let mut memory = self.memory();
        memory.taken.retain(|(id, _), _| id != pane_id);
        memory.last.remove(pane_id);
    }

    /// Runs `dawsha http <args>` for the pane holding this id and secret.
    pub fn handle(self: &Arc<Self>, args: &[String], pane_id: &str, token: &str) -> AgentReply {
        let secret = Secret { id: pane_id, token };
        let envelope = match self.dispatch(args, &secret) {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(error) => {
                json!({"ok": false, "error": {"code": error.code, "message": short_message(&error.message)}})
            }
        };
        let ok = envelope["ok"] == true;
        let out = envelope.to_string();
        if out.len() > REPLY_MAX {
            return AgentReply {
                ok: false,
                out: json!({"ok": false, "error": {"code": "too_large", "message": "The result is too large to return."}}).to_string(),
            };
        }
        AgentReply { ok, out }
    }

    /// Runs on arrival and again after every wait, so turning access off or closing the pane takes effect at once.
    fn authorize(&self, secret: &Secret<'_>) -> Result<PaneIdentity, Fail> {
        let identity = self
            .host
            .authenticate(secret.id, secret.token)
            .filter(|identity| identity.agent != "shell")
            .ok_or_else(|| {
                fail(
                    "unauthorized",
                    "Run this from an agent pane Dawsha started; a valid pane id and secret are required.",
                )
            })?;
        if self.host.settings().access == AgentAccess::Off {
            return Err(fail("http_access_off", ACCESS_OFF));
        }
        Ok(identity)
    }

    fn take(&self, pane: &str, prompt: bool) -> bool {
        let limit = if prompt { 30 } else { 240 };
        let now = Instant::now();
        let mut memory = self.memory();
        let times = memory.taken.entry((pane.to_string(), prompt)).or_default();
        while times
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(60))
        {
            times.pop_front();
        }
        if times.len() >= limit {
            return false;
        }
        times.push_back(now);
        true
    }

    fn dispatch(self: &Arc<Self>, args: &[String], secret: &Secret<'_>) -> Result<Value, Fail> {
        let identity = self.authorize(secret)?;
        let action = args::parse(args.get(1..).unwrap_or_default())
            .map_err(|message| fail("bad_request", message))?;
        let prompt = matches!(action.kind, Kind::Send | Kind::Run | Kind::Runner);
        if !self.take(&identity.pane_id, prompt) {
            return Err(fail(
                "rate_limited",
                "Too many HTTP commands from this pane. Try again in one minute.",
            ));
        }
        if action.kind == Kind::Last {
            return Ok(self.last(&identity.pane_id, action.count));
        }
        let root = project_root(&identity.cwd).map_err(|message| fail("bad_request", message))?;
        let caller = Caller {
            pane_id: identity.pane_id,
            agent: identity.agent,
            project: identity.cwd,
            root,
        };
        let workspace = self
            .host
            .load_workspace(&caller.project)
            .map_err(|message| fail("other", message))?;
        match action.kind {
            Kind::Envs => Ok(self.envs(&caller, &workspace)),
            Kind::List => Ok(rows(&workspace, "collections")
                .flat_map(collection_paths)
                .collect()),
            Kind::Mock => self.mock(&action, &caller, secret, &workspace),
            Kind::Runner => self.runner(&action, &caller, secret, workspace),
            _ => self.one(&action, &caller, secret, workspace),
        }
    }

    fn envs(&self, caller: &Caller, workspace: &Value) -> Value {
        let active = self.host.active_environment(&caller.project);
        rows(workspace, "environments")
            .map(|env| {
                let variables: Vec<Value> = rows(env, "variables")
                    .map(|v| json!({"key": v["key"], "type": v["type"], "enabled": v["enabled"]}))
                    .collect();
                json!({"id": env["id"], "name": env["name"],
                    "active": Some(text(env, "id")) == active.as_deref(), "variables": variables})
            })
            .collect()
    }

    fn environment(
        &self,
        caller: &Caller,
        workspace: &Value,
        name: Option<&str>,
    ) -> Result<Option<String>, Fail> {
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            let active = self.host.active_environment(&caller.project);
            return Ok(by_id(workspace, "environments", active.as_deref()).and(active));
        };
        rows(workspace, "environments")
            .find(|env| text(env, "id") == name || text(env, "name") == name)
            .map(|env| Some(text(env, "id").to_string()))
            .ok_or_else(|| {
                fail(
                    "bad_request",
                    format!("No HTTP environment named '{}'.", short(name)),
                )
            })
    }

    /// The newest responses of this pane, fewer when they would not fit in one reply.
    fn last(&self, pane: &str, count: usize) -> Value {
        let memory = self.memory();
        let mut size = 0;
        let found: Vec<Value> = memory
            .last
            .get(pane)
            .into_iter()
            .flatten()
            .take(count)
            .take_while(|item| {
                size += item.to_string().len();
                size < REPLY_MAX - 1024
            })
            .cloned()
            .collect();
        Value::Array(found)
    }

    fn remember(&self, pane: &str, result: Value) {
        let mut memory = self.memory();
        let list = memory.last.entry(pane.to_string()).or_default();
        list.push_front(result);
        list.truncate(100);
        let mut size = 0;
        let keep = list
            .iter()
            .take_while(|item| {
                size += item.to_string().len();
                size < 4 * REPLY_MAX
            })
            .count();
        list.truncate(keep.max(1));
    }
}

fn short_message(message: &str) -> String {
    message.chars().take(2000).collect()
}

/// The pane's folder with links resolved. It must be a local folder whose HTTP workspace lies inside it.
fn project_root(cwd: &str) -> Result<PathBuf, String> {
    const NONE: &str = "This pane has no project folder the HTTP workspace can be read from.";
    let folder = Path::new(cwd);
    if cwd.is_empty() || !dawsha_core::local_path::is_local(folder) || !folder.is_absolute() {
        return Err(NONE.into());
    }
    let root = std::fs::canonicalize(folder).map_err(|_| NONE.to_string())?;
    if !dawsha_core::local_path::is_local(&root) || !root.is_dir() {
        return Err(NONE.into());
    }
    let workspace = folder.join(".dawsha").join("http");
    if workspace.symlink_metadata().is_ok() || folder.join(".dawsha").symlink_metadata().is_ok() {
        let resolved = std::fs::canonicalize(&workspace)
            .or_else(|_| std::fs::canonicalize(folder.join(".dawsha")))
            .map_err(|_| NONE.to_string())?;
        if !resolved.starts_with(&root) {
            return Err("The HTTP workspace points outside the project folder.".into());
        }
    }
    Ok(root)
}

/// A file named by a request, resolved inside the project; refused before any file call when it is not local.
fn confine(root: &Path, path: &str) -> Result<PathBuf, String> {
    const OUTSIDE: &str = "Agents can only read files inside the project folder";
    if !dawsha_core::local_path::is_local(Path::new(path)) {
        return Err(OUTSIDE.into());
    }
    let target = std::fs::canonicalize(root.join(path))
        .map_err(|_| "That file does not exist inside the project folder".to_string())?;
    if target == root || !target.starts_with(root) || !dawsha_core::local_path::is_local(&target) {
        return Err(OUTSIDE.into());
    }
    Ok(target)
}
