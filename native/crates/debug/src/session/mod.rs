//! One debug session: the adapter connection (plus js-debug style child connections) and the state the UI sees (session.ts).
//! Its parts live in sibling modules: wire-level breakpoints, adapter events and child sessions, and inspection (stack, variables, evaluate).

pub mod breakpoints_wire;
pub mod events;
pub mod gate;
pub mod inspect;

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::Duration;

use dawsha_services::ServiceError;
use serde_json::{json, Value};

use crate::dap::client::{DapClient, REQUEST_TIMEOUT};
use crate::dap::launcher::{Adapter, AdapterOpener, AdapterSpec, Sibling};
use crate::model::{
    DebugControl, DebugEvent, ExceptionFilter, OutputCategory, SessionSnapshot, SessionState,
    SourceBreakpoint, StackFrameInfo,
};
use crate::DebugResult;
use gate::Gate;

const LAUNCH_TIMEOUT: Duration = Duration::from_secs(120);
const STOP_GRACE: Duration = Duration::from_secs(3);
const STOPPED_BEFORE_START: &str = "The debug session was stopped before it started.";

/// Which adapter family the session talks to: picks small differences in the handshake and the exception filter names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Dotnet,
    Node,
    Python,
    Fake,
}

impl Family {
    /// The adapter id sent in the initialize request.
    pub fn as_str(self) -> &'static str {
        match self {
            Family::Dotnet => "dotnet",
            Family::Node => "node",
            Family::Python => "python",
            Family::Fake => "fake",
        }
    }
}

/// Whether the DAP launch request is a launch or an attach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchKind {
    Launch,
    Attach,
}

impl LaunchKind {
    /// The DAP command name.
    pub fn command(self) -> &'static str {
        match self {
            LaunchKind::Launch => "launch",
            LaunchKind::Attach => "attach",
        }
    }
}

/// Everything needed to open one session.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugLaunchRequest {
    pub folder: String,
    pub app_id: String,
    pub name: String,
    pub adapter: AdapterSpec,
    pub family: Family,
    pub request: LaunchKind,
    /// The body of the DAP launch or attach request.
    pub args: Value,
    /// Absolute folder: stack frame paths inside it are reported repo-relative.
    pub root: String,
    /// Breakpoints per repo-relative file, in the order they were saved.
    pub breakpoints: Vec<(String, Vec<SourceBreakpoint>)>,
    pub exceptions: Vec<ExceptionFilter>,
}

/// Receives output text of a session: app id, category and text.
pub type OutputSink = Arc<dyn Fn(&str, OutputCategory, &str) + Send + Sync>;

/// What a session needs from its host.
pub struct SessionDeps {
    pub open: Arc<dyn AdapterOpener>,
    pub emit: Arc<dyn Fn(DebugEvent) + Send + Sync>,
    pub output: OutputSink,
    /// Called once when the session is over, after its last event.
    pub done: Arc<dyn Fn(&str) + Send + Sync>,
}

pub(crate) type TailFn = Arc<dyn Fn() -> String + Send + Sync>;

/// A cheap handle on one adapter connection.
#[derive(Clone)]
pub(crate) struct LinkHandle {
    pub id: u64,
    pub child: bool,
    pub client: DapClient,
    pub initialized: Arc<Gate>,
    pub tail: TailFn,
    pub sibling: Option<Sibling>,
}

/// A connection plus the state that changes while the session runs.
pub(crate) struct LinkState {
    pub handle: LinkHandle,
    pub caps: Value,
    pub thread_id: Option<i64>,
    pub ready: bool,
}

pub(crate) struct State {
    pub status: SessionState,
    pub reason: Option<String>,
    pub description: Option<String>,
    pub top: Option<StackFrameInfo>,
    pub links: Vec<LinkState>,
    pub breakpoints: Vec<(String, Vec<SourceBreakpoint>)>,
    pub exceptions: Vec<ExceptionFilter>,
    pub ended: bool,
    pub expand_flat: HashSet<i64>,
    pub quiet: bool,
}

pub(crate) struct Core {
    pub id: String,
    pub request: DebugLaunchRequest,
    pub deps: SessionDeps,
    pub state: Mutex<State>,
    pub next_link: AtomicU64,
}

/// One debug session. Cloning shares it.
#[derive(Clone)]
pub struct DebugSession {
    pub(crate) core: Arc<Core>,
}

pub(crate) fn upgrade(weak: &Weak<Core>) -> Option<DebugSession> {
    weak.upgrade().map(|core| DebugSession { core })
}

/// The main connection: the first one that is not a child.
pub(crate) fn main_of(state: &State) -> Option<&LinkState> {
    state.links.iter().find(|link| !link.handle.child)
}

/// The connection that receives control and inspection: the last ready child, else the main one.
pub(crate) fn target_of(state: &State) -> Option<&LinkState> {
    state
        .links
        .iter()
        .rev()
        .find(|link| link.handle.child && link.ready)
        .or_else(|| main_of(state))
}

/// JavaScript truthiness of a capability value.
pub(crate) fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

pub(crate) fn initialize_args(family: Family, with_locale: bool) -> Value {
    let mut args = json!({
        "clientID": "dawsha",
        "clientName": "Dawsha",
        "adapterID": family.as_str(),
        "linesStartAt1": true,
        "columnsStartAt1": true,
        "pathFormat": "path",
        "supportsVariableType": true,
        "supportsVariablePaging": true,
        "supportsRunInTerminalRequest": false,
        "supportsStartDebuggingRequest": true
    });
    if with_locale {
        if let Some(object) = args.as_object_mut() {
            object.insert("locale".to_string(), json!("en"));
        }
    }
    args
}

pub(crate) fn stopped_before_start() -> ServiceError {
    ServiceError::new(STOPPED_BEFORE_START)
}

/// Adds the adapter's stderr tail to a failure, the way the UI shows it.
fn with_tail(error: &ServiceError, tail: &str) -> ServiceError {
    let tail = tail.trim();
    if tail.is_empty() {
        return ServiceError::new(error.message());
    }
    ServiceError::new(format!("{} {}", error.message(), tail).trim().to_string())
}

/// Starts a request on its own thread so the caller can wait on the gate first. A refused launch fails the gate.
pub(crate) fn launch_request(
    link: &LinkHandle,
    command: &'static str,
    args: Value,
) -> Receiver<Result<Value, String>> {
    let (tx, rx) = channel();
    let client = link.client.clone();
    let gate = Arc::clone(&link.initialized);
    thread::spawn(move || {
        let answer = client.request_within(command, Some(args), LAUNCH_TIMEOUT);
        if let Err(message) = &answer {
            gate.fail(message.clone());
        }
        let _ = tx.send(answer);
    });
    rx
}

pub(crate) fn await_launch(rx: Receiver<Result<Value, String>>) -> DebugResult<()> {
    match rx.recv() {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(message)) => Err(ServiceError::new(message)),
        Err(_) => Err(stopped_before_start()),
    }
}

impl DebugSession {
    /// A session that has not started yet.
    pub fn new(id: String, request: DebugLaunchRequest, deps: SessionDeps) -> Self {
        let state = State {
            status: SessionState::Starting,
            reason: None,
            description: None,
            top: None,
            links: Vec::new(),
            breakpoints: request.breakpoints.clone(),
            exceptions: request.exceptions.clone(),
            ended: false,
            expand_flat: HashSet::new(),
            quiet: false,
        };
        Self {
            core: Arc::new(Core {
                id,
                request,
                deps,
                state: Mutex::new(state),
                next_link: AtomicU64::new(1),
            }),
        }
    }

    /// The session id.
    pub fn id(&self) -> &str {
        &self.core.id
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.core
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn ended(&self) -> bool {
        self.lock().ended
    }

    pub(crate) fn publish(&self) {
        let snapshot = self.snapshot();
        (self.core.deps.emit)(DebugEvent::Session(snapshot));
    }

    /// The session as the UI sees it now.
    pub fn snapshot(&self) -> SessionSnapshot {
        let state = self.lock();
        let request = &self.core.request;
        let thread_id = target_of(&state).and_then(|link| link.thread_id);
        SessionSnapshot {
            id: self.core.id.clone(),
            app_id: request.app_id.clone(),
            folder: request.folder.clone(),
            name: request.name.clone(),
            state: state.status,
            thread_id,
            reason: state.reason.clone(),
            top: state.top.clone(),
            description: state.description.clone(),
        }
    }

    /// Opens the adapter and runs the handshake. A failure ends the session and is returned with the adapter's own output.
    pub fn start(&self) -> DebugResult<SessionSnapshot> {
        self.publish();
        if let Err(error) = self.begin() {
            self.finish();
            return Err(error);
        }
        Ok(self.snapshot())
    }

    fn begin(&self) -> DebugResult<()> {
        let adapter = self.core.deps.open.open(&self.core.request.adapter)?;
        if self.ended() {
            (adapter.close)();
            return Err(stopped_before_start());
        }
        let link = self.attach(adapter, false);
        if let Err(error) = self.handshake(&link) {
            return Err(with_tail(&error, &(link.tail)()));
        }
        let mut state = self.lock();
        if state.status == SessionState::Starting {
            state.status = SessionState::Running;
            drop(state);
            self.publish();
        }
        Ok(())
    }

    fn handshake(&self, link: &LinkHandle) -> DebugResult<()> {
        let request = &self.core.request;
        let caps = link
            .client
            .request("initialize", Some(initialize_args(request.family, true)))
            .map_err(ServiceError::new)?;
        self.set_caps(link.id, caps);
        self.check_running()?;
        let launched = launch_request(link, request.request.command(), request.args.clone());
        link.initialized.wait().map_err(ServiceError::new)?;
        self.check_running()?;
        self.configure(link)?;
        self.check_running()?;
        await_launch(launched)?;
        self.check_running()
    }

    fn check_running(&self) -> DebugResult<()> {
        if self.ended() {
            return Err(stopped_before_start());
        }
        Ok(())
    }

    fn set_caps(&self, id: u64, caps: Value) {
        if let Some(link) = self
            .lock()
            .links
            .iter_mut()
            .find(|link| link.handle.id == id)
        {
            link.caps = caps;
        }
    }

    fn caps_of(&self, id: u64) -> Value {
        self.lock()
            .links
            .iter()
            .find(|link| link.handle.id == id)
            .map(|link| link.caps.clone())
            .unwrap_or_else(|| json!({}))
    }

    fn mark_ready(&self, id: u64) {
        if let Some(link) = self
            .lock()
            .links
            .iter_mut()
            .find(|link| link.handle.id == id)
        {
            link.ready = true;
        }
    }

    pub(crate) fn attach(&self, adapter: Adapter, child: bool) -> LinkHandle {
        let id = self.core.next_link.fetch_add(1, Ordering::SeqCst);
        let Adapter {
            reader,
            writer,
            close,
            tail,
            sibling,
            pid: _,
        } = adapter;
        let client = DapClient::connect(reader, writer, close, REQUEST_TIMEOUT);
        let handle = LinkHandle {
            id,
            child,
            client: client.clone(),
            initialized: Arc::new(Gate::new()),
            tail,
            sibling,
        };
        self.lock().links.push(LinkState {
            handle: handle.clone(),
            caps: json!({}),
            thread_id: None,
            ready: false,
        });
        let weak = Arc::downgrade(&self.core);
        client.on_event(Arc::new(move |event| {
            if let Some(session) = upgrade(&weak) {
                session.on_event(id, event);
            }
        }));
        client.on_reverse(
            "runInTerminal",
            Arc::new(|_| Err("runInTerminal is not supported.".to_string())),
        );
        let weak = Arc::downgrade(&self.core);
        client.on_reverse(
            "startDebugging",
            Arc::new(move |args| {
                if let Some(session) = upgrade(&weak) {
                    session.spawn_child(id, args.clone());
                }
                Ok(json!({}))
            }),
        );
        let weak = Arc::downgrade(&self.core);
        client.on_close(Arc::new(move |_| {
            if let Some(session) = upgrade(&weak) {
                session.on_link_closed(id, child);
            }
        }));
        handle
    }

    fn on_link_closed(&self, id: u64, child: bool) {
        if self.lock().quiet {
            return;
        }
        if child {
            self.child_ended(id);
        } else {
            self.finish();
        }
    }

    pub(crate) fn configure(&self, link: &LinkHandle) -> DebugResult<()> {
        let breakpoints = self.lock().breakpoints.clone();
        for (file, items) in &breakpoints {
            self.send_breakpoints(link, file, items)?;
        }
        self.send_exceptions(link)?;
        if is_truthy(
            self.caps_of(link.id)
                .get("supportsConfigurationDoneRequest"),
        ) {
            link.client
                .request("configurationDone", Some(json!({})))
                .map_err(ServiceError::new)?;
        }
        self.mark_ready(link.id);
        Ok(())
    }

    /// The connection control and inspection go to, with its thread.
    pub(crate) fn target(&self) -> Option<(LinkHandle, Option<i64>)> {
        let state = self.lock();
        target_of(&state).map(|link| (link.handle.clone(), link.thread_id))
    }

    pub(crate) fn need(&self) -> DebugResult<(LinkHandle, Option<i64>)> {
        self.target()
            .ok_or_else(|| ServiceError::new("The debug session is not running."))
    }

    /// Sends a control to the session. Stepping and continuing move the UI to running; a stop ends the session.
    pub fn control(&self, control: DebugControl) -> DebugResult<()> {
        let Some((link, thread)) = self.target() else {
            return Ok(());
        };
        let thread = json!({ "threadId": thread.unwrap_or(1) });
        let send = |command: &str| {
            link.client
                .request(command, Some(thread.clone()))
                .map_err(ServiceError::new)
        };
        match control {
            DebugControl::Continue => {
                send("continue")?;
                self.resume();
            }
            DebugControl::Pause => {
                send("pause")?;
            }
            DebugControl::StepOver => {
                send("next")?;
                self.resume();
            }
            DebugControl::StepInto => {
                send("stepIn")?;
                self.resume();
            }
            DebugControl::StepOut => {
                send("stepOut")?;
                self.resume();
            }
            DebugControl::Restart => self.restart()?,
            DebugControl::Stop => self.stop()?,
        }
        Ok(())
    }

    fn resume(&self) {
        {
            let mut state = self.lock();
            state.top = None;
            state.reason = None;
            state.description = None;
            state.status = SessionState::Running;
            state.expand_flat.clear();
        }
        self.publish();
    }

    fn restart(&self) -> DebugResult<()> {
        let main = self
            .lock()
            .links
            .iter()
            .find(|link| !link.handle.child)
            .map(|link| (link.handle.clone(), link.caps.clone()));
        if let Some((handle, caps)) = main {
            if is_truthy(caps.get("supportsRestartRequest")) {
                handle
                    .client
                    .request(
                        "restart",
                        Some(json!({ "arguments": self.core.request.args })),
                    )
                    .map_err(ServiceError::new)?;
                return Ok(());
            }
        }
        let closing: Vec<LinkHandle> = {
            let mut state = self.lock();
            state.quiet = true;
            state.links.drain(..).map(|link| link.handle).collect()
        };
        for handle in &closing {
            handle.client.close();
        }
        {
            let mut state = self.lock();
            state.quiet = false;
            state.status = SessionState::Starting;
            state.top = None;
        }
        self.publish();
        self.begin()
    }

    /// Asks the debuggee to end, then closes every connection and ends the session.
    pub fn stop(&self) -> DebugResult<()> {
        let main = self
            .lock()
            .links
            .iter()
            .find(|link| !link.handle.child)
            .map(|link| link.handle.clone());
        if let Some(main) = main {
            if !main.client.is_closed() {
                let terminate = self.core.request.request == LaunchKind::Launch;
                let _ = main.client.request_within(
                    "disconnect",
                    Some(json!({ "restart": false, "terminateDebuggee": terminate })),
                    STOP_GRACE,
                );
            }
        }
        self.finish();
        Ok(())
    }

    pub(crate) fn finish(&self) {
        let links = {
            let mut state = self.lock();
            if state.ended {
                return;
            }
            state.ended = true;
            state.status = SessionState::Ended;
            state.top = None;
            std::mem::take(&mut state.links)
        };
        for link in &links {
            link.handle.client.close();
        }
        self.publish();
        (self.core.deps.done)(&self.core.id);
    }

    /// Output from the adapter or a child, sent to the app the session belongs to.
    pub(crate) fn output(&self, text: &str, category: OutputCategory) {
        (self.core.deps.output)(&self.core.request.app_id, category, text);
    }
}
