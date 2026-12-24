//! What the dawsha-missions MCP tool may do from an agent pane: list, read and draft missions, only for the pane's own registered repository.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::inventory::ProjectRef;
use crate::limits::{js_len, DOCUMENT_BYTES, DOCUMENT_CHARS, LABEL_CHARS};
use crate::model::Worker;
use crate::model::{validate_plan, Autonomy, MissionTask, Plan};
use crate::planning::{analyze, screen_text, source_text, Inventory};
use crate::view::MissionView;
use crate::workers::resolve_workers;

const MAX_LISTED: usize = 50;
const MAX_QUESTIONS: usize = 20;
const LABEL_SHOWN: usize = 200;
const DRAFT_LIMIT: usize = 5;
const OTHER_LIMIT: usize = 60;
const WINDOW: Duration = Duration::from_secs(60);

/// Credentials the CLI attaches to a request: the pane's id and its secret.
#[derive(Clone, PartialEq, Eq)]
pub struct PaneCredentials {
    pub id: String,
    pub token: String,
}

impl std::fmt::Debug for PaneCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneCredentials")
            .field("id", &self.id)
            .field("token", &"hidden")
            .finish()
    }
}

/// A command from a pane: its arguments (the first is the tool name), the folder it runs in, and its credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliRequest {
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub pane: Option<PaneCredentials>,
}

/// The reply: whether it worked, its exit code and the JSON text the agent reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliReply {
    pub ok: bool,
    pub exit: i32,
    pub out: String,
}

/// Who a pane is, once its secret checks out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneIdentity {
    pub pane_id: String,
    pub agent: String,
    pub cwd: PathBuf,
}

/// An inventory failure: `system` marks a failure from the machine (which may name private paths) rather than a planning sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryError {
    pub message: String,
    pub system: bool,
}

/// What the bridge needs from the app: panes, settings, the missions and the repository readers.
pub trait BridgeHost: Send + Sync {
    /// The identity of the pane holding this secret, if it is still live.
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity>;
    /// Whether Mission access for agents is on (true only when the setting is exactly on).
    fn access_enabled(&self) -> bool;
    /// The registered projects.
    fn projects(&self) -> Vec<ProjectRef>;
    /// Every mission, newest first, as the engine shows it.
    fn missions(&self) -> Vec<MissionView>;
    /// Stores a new draft mission and returns its id.
    fn create(&self, plan: Plan) -> Result<String, String>;
    /// The repository top-level folder for a path, when the path is inside a repository.
    fn repo_root(&self, folder: &Path) -> Option<PathBuf>;
    /// The committed files of a registered project for planning.
    fn inventory(&self, projects: &[ProjectRef], id: &str) -> Result<Inventory, InventoryError>;
}

/// Per-pane limits: drafts count as starts, everything else as other commands.
pub struct RateLimiter {
    taken: Mutex<HashMap<(String, &'static str), VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        RateLimiter {
            taken: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one allowance from the bucket, or refuses when the pane has used its share in the last minute.
    pub fn take(&self, pane: &str, bucket: &'static str, now: Instant) -> bool {
        let limit = if bucket == "start" {
            DRAFT_LIMIT
        } else {
            OTHER_LIMIT
        };
        let mut taken = self.taken.lock().unwrap_or_else(|e| e.into_inner());
        let times = taken.entry((pane.to_string(), bucket)).or_default();
        while times
            .front()
            .is_some_and(|t| now.duration_since(*t) >= WINDOW)
        {
            times.pop_front();
        }
        if times.len() >= limit {
            return false;
        }
        times.push_back(now);
        true
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

/// Handles one command from an agent pane.
pub struct MissionAgentBridge<H: BridgeHost> {
    host: H,
    limiter: RateLimiter,
}

/// A failure with a code and a message safe to show the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fail {
    code: &'static str,
    message: String,
    safe: bool,
}

fn fail(code: &'static str, message: impl Into<String>) -> Fail {
    Fail {
        code,
        message: message.into(),
        safe: true,
    }
}

fn planning_fail(message: String) -> Fail {
    fail("bad_request", message)
}

struct Caller {
    pane_id: String,
    agent: String,
    cwd: PathBuf,
}

fn more_secrets() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r"(?i)eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+|AIza[A-Za-z0-9_-]{30,}|xox[abprs]-[A-Za-z0-9-]{10,}|(?:pwd|passwd|accountkey|sharedaccesskey|client_secret)\s*=\s*\S")
            .expect("static pattern compiles")
    })
}

fn unplain() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new("[\u{0}-\u{8}\u{b}\u{c}\u{e}-\u{1f}\u{7f}\u{202a}-\u{202e}\u{2066}-\u{2069}]")
            .expect("static pattern compiles")
    })
}

fn drive_or_unc() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r#"(?:\b[A-Za-z]:[\\/]|\\\\)[^\s`'")\]]*"#).expect("static pattern compiles")
    })
}

fn slash_path() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r#"(^|[^\w./-])~?/[\w.][^\s`'")\]]*"#).expect("static pattern compiles")
    })
}

fn has_secret(text: &str) -> bool {
    if more_secrets().is_match(text) {
        return true;
    }
    let head: String = text.chars().take(LABEL_CHARS).collect();
    screen_text(if head.is_empty() { "-" } else { &head }).is_err()
}

/// One short line of plan text, without credentials or places on this computer.
fn label(text: &str) -> String {
    let line = text.split('\n').next().unwrap_or("").trim();
    if has_secret(line) {
        return "[hidden]".into();
    }
    let hidden = slash_path()
        .replace_all(&drive_or_unc().replace_all(line, "[path]"), "$1[path]")
        .into_owned();
    hidden.chars().take(LABEL_SHOWN).collect()
}

fn summary(m: &MissionView) -> Value {
    json!({
        "id": m.id,
        "title": label(&m.plan.title),
        "status": m.status,
        "revision": m.revision,
        "tasks": {
            "total": m.tasks.len(),
            "done": m.tasks.iter().filter(|t| t.state == "done").count(),
            "failed": m.tasks.iter().filter(|t| t.state == "failed").count(),
        }
    })
}

fn blocked_reason(m: &MissionView, index: usize) -> Option<String> {
    let progress = &m.tasks[index];
    if progress.state == "done" {
        return None;
    }
    if progress.orphaned {
        return Some("Interrupted. Recover it in Dawsha.".into());
    }
    if progress.state == "failed" {
        return Some(format!(
            "Failed after {} attempts. Retry or hand it off in Dawsha.",
            progress.attempts
        ));
    }
    if progress.active {
        return None;
    }
    let done: Vec<&str> = m
        .plan
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, _)| m.tasks[*i].state == "done")
        .map(|(_, t)| t.id.as_str())
        .collect();
    let unmet: Vec<&str> = m.plan.tasks[index]
        .needs
        .iter()
        .map(String::as_str)
        .filter(|id| !done.contains(id))
        .collect();
    if !unmet.is_empty() {
        return Some(format!("Waiting for {}.", unmet.join(", ")));
    }
    if m.status == "draft" {
        return Some("Waiting for approval in Dawsha.".into());
    }
    match m.status.as_str() {
        "paused" => Some("The mission is paused.".to_string()),
        "aborted" => Some("The mission was aborted.".to_string()),
        _ => None,
    }
}

fn detail(m: &MissionView) -> Value {
    let mut value = summary(m);
    let tasks: Vec<Value> = m
        .plan
        .tasks
        .iter()
        .enumerate()
        .map(|(i, task): (usize, &MissionTask)| {
            json!({
                "id": task.id,
                "title": label(&task.title),
                "state": m.tasks[i].state,
                "attempts": m.tasks[i].attempts,
                "active": m.tasks[i].active,
                "needs": task.needs,
                "blocked": blocked_reason(m, i),
            })
        })
        .collect();
    value["waiting"] = m.waiting.clone().map_or(Value::Null, Value::String);
    value["tasks"] = Value::Array(tasks);
    value
}

fn within(m: &MissionView, root: &str) -> bool {
    m.plan.tasks.iter().all(|t| t.repo == root)
        && m.plan
            .bases
            .as_ref()
            .is_none_or(|b| b.keys().all(|repo| repo == root))
}

fn reply(ok: bool, exit: i32, body: Value) -> CliReply {
    CliReply {
        ok,
        exit,
        out: body.to_string(),
    }
}

fn draft_document_ok(document: &str) -> Result<(), Fail> {
    if js_len(document) > DOCUMENT_CHARS || document.len() > DOCUMENT_BYTES {
        return Err(fail(
            "bad_request",
            format!(
                "The document is limited to {} characters and {} bytes.",
                group(DOCUMENT_CHARS),
                group(DOCUMENT_BYTES)
            ),
        ));
    }
    if unplain().is_match(document) || more_secrets().is_match(document) {
        return Err(fail(
            "bad_request",
            "Use plain text or Markdown without control characters or credentials.",
        ));
    }
    Ok(())
}

fn group(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl<H: BridgeHost> MissionAgentBridge<H> {
    pub fn new(host: H) -> Self {
        MissionAgentBridge {
            host,
            limiter: RateLimiter::new(),
        }
    }

    /// Forgets the rate-limit history of a pane that closed.
    pub fn forget_pane(&self, pane_id: &str) {
        let mut taken = self.limiter.taken.lock().unwrap_or_else(|e| e.into_inner());
        taken.retain(|(id, _), _| id != pane_id);
    }

    /// Runs one command and returns the reply the agent reads. Only safe sentences reach the agent; anything else is reported generically.
    pub fn handle(&self, request: &CliRequest) -> CliReply {
        match self.dispatch(request) {
            Ok(result) => reply(true, 0, json!({ "ok": true, "result": result })),
            Err(error) => {
                let shown = if error.safe {
                    json!({ "code": error.code, "message": error.message })
                } else {
                    json!({ "code": "other", "message": "The mission command failed. Open Missions in Dawsha." })
                };
                reply(false, 1, json!({ "ok": false, "error": shown }))
            }
        }
    }

    fn dispatch(&self, request: &CliRequest) -> Result<Value, Fail> {
        let caller = self.authorize(request)?;
        let action = request.args.get(1).map(String::as_str).unwrap_or("");
        let rest: Vec<&str> = request.args.iter().skip(2).map(String::as_str).collect();
        let bucket = if action == "draft" { "start" } else { "other" };
        if !self.limiter.take(&caller.pane_id, bucket, Instant::now()) {
            return Err(fail(
                "rate_limited",
                "Too many mission commands from this pane. Try again in one minute.",
            ));
        }
        self.run(request, &caller, action, &rest)
    }

    /// Runs on arrival and again after every wait, so turning access off or closing the pane takes effect at once.
    fn authorize(&self, request: &CliRequest) -> Result<Caller, Fail> {
        let identity = request
            .pane
            .as_ref()
            .and_then(|p| self.host.authenticate(&p.id, &p.token))
            .filter(|i| i.agent != "shell")
            .ok_or_else(|| {
                fail(
                    "unauthorized",
                    "Run this from an agent pane Dawsha started.",
                )
            })?;
        if !self.host.access_enabled() {
            return Err(fail(
                "missions_access_off",
                "Mission access for agents is off in Dawsha Settings.",
            ));
        }
        Ok(Caller {
            pane_id: identity.pane_id,
            agent: identity.agent,
            cwd: identity.cwd,
        })
    }

    fn run(
        &self,
        request: &CliRequest,
        caller: &Caller,
        action: &str,
        rest: &[&str],
    ) -> Result<Value, Fail> {
        let arity: Option<usize> = match action {
            "list" => Some(0),
            "status" | "draft" => Some(1),
            _ => None,
        };
        if Some(rest.len()) != arity {
            return Err(fail(
                "bad_request",
                "Use missions list, missions status <id> or missions draft <document>.",
            ));
        }
        if action == "draft" {
            return self.draft(request, caller, rest[0]);
        }
        let (_, root) = self.project(&caller.cwd)?;
        self.authorize(request)?;
        let visible: Vec<MissionView> = self
            .host
            .missions()
            .into_iter()
            .filter(|m| within(m, &root))
            .collect();
        if action == "list" {
            return Ok(Value::Array(
                visible.iter().take(MAX_LISTED).map(summary).collect(),
            ));
        }
        let mission = visible
            .iter()
            .find(|m| m.id == rest[0])
            .ok_or_else(|| fail("not_found", "No such mission in this project."))?;
        Ok(detail(mission))
    }

    /// The registered project whose repository root holds the pane's folder.
    fn project(&self, cwd: &Path) -> Result<(ProjectRef, String), Fail> {
        let top = self
            .host
            .repo_root(cwd)
            .and_then(|t| crate::paths::canonical(&t));
        if let Some(root) = top {
            for project in self.host.projects() {
                if crate::paths::same_location(&project.folder, &root) {
                    return Ok((project.clone(), root.to_string_lossy().into_owned()));
                }
            }
        }
        Err(fail(
            "no_project",
            "This pane is not in a repository registered as a Dawsha project.",
        ))
    }

    fn draft(&self, request: &CliRequest, caller: &Caller, document: &str) -> Result<Value, Fail> {
        draft_document_ok(document)?;
        let text = source_text(document).map_err(planning_fail)?;
        let (project, _) = self.project(&caller.cwd)?;
        let inventory = self
            .host
            .inventory(std::slice::from_ref(&project), &project.id)
            .map_err(|e| {
                if e.system {
                    Fail {
                        code: "other",
                        message: e.message,
                        safe: false,
                    }
                } else {
                    planning_fail(e.message)
                }
            })?;
        let analysis = analyze(&text, std::slice::from_ref(&inventory)).map_err(planning_fail)?;
        if analysis
            .tasks
            .iter()
            .any(|t| t.repo.is_empty() || t.paths.is_empty())
        {
            return Err(fail("bad_request", "Name the files each task changes, for example with a \"Files:\" line under the task."));
        }
        let workers = resolve_workers(
            &[
                Worker {
                    id: format!("{}-implementer", caller.agent),
                    provider: caller.agent.clone(),
                    model: None,
                },
                Worker {
                    id: format!("{}-reviewer", caller.agent),
                    provider: caller.agent.clone(),
                    model: None,
                },
            ],
            false,
        )
        .map_err(planning_fail)?;
        let plan = Plan {
            title: analysis.title.clone(),
            constraints: if analysis.constraints.is_empty() {
                "Change only the listed files. Preserve existing behavior outside the goal.".into()
            } else {
                analysis.constraints.clone()
            },
            tasks: analysis.tasks.clone(),
            workers,
            bases: Some([(inventory.root.clone(), inventory.head.clone())].into()),
            parallel: 1,
            reserve: 20,
            retries: 1,
            autonomy: Autonomy::Step,
            allow_switch: Some(false),
        };
        validate_plan(&plan).map_err(planning_fail)?;
        self.authorize(request)?;
        if !self
            .host
            .projects()
            .iter()
            .any(|p| p.id == project.id && p.folder == project.folder)
        {
            return Err(fail(
                "no_project",
                "The project was removed while planning.",
            ));
        }
        let id = self.host.create(plan).map_err(|e| fail("other", e))?;
        Ok(json!({
            "id": id,
            "status": "draft",
            "revision": 0,
            "tasks": analysis.tasks.len(),
            "questions": analysis.questions.iter().take(MAX_QUESTIONS).map(|q| label(q)).collect::<Vec<_>>(),
            "note": "Nothing runs until the person reviews and approves this draft in Dawsha.",
        }))
    }
}
