//! The debug service the app uses: validates requests, saves breakpoints, and drives the sessions (sessions.ts and the host's op table).
//! The adapters run in this process. Each output chunk is sent at once, split at 80,000 characters, with a rising seq per app.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dawsha_services::run_launch::kill_run_tree;
use dawsha_services::ServiceError;

use crate::breakpoints::BreakpointStore;
use crate::dap::launcher::{Adapter, AdapterOpener, AdapterSpec};
use crate::model::{
    DebugControl, DebugEvent, EvalResult, ExceptionFilter, OutputCategory, SavedBreakpoints,
    ScopeInfo, SessionSnapshot, SourceBreakpoint, StackPage, VariablePage, VALUE_BYTES,
};
use crate::protocol::EvalContext;
use crate::session::{DebugLaunchRequest, DebugSession, SessionDeps};
use crate::DebugResult;

const OUTPUT_CHUNK_CHARS: usize = 80_000;
const MAX_ITEMS: usize = 500;
const MAX_TEXT: usize = 4096;

type Listener = Arc<dyn Fn(DebugEvent) + Send + Sync>;

/// Opens adapters through an inner opener and remembers the process ids that are still open.
struct TrackingOpener {
    inner: Arc<dyn AdapterOpener>,
    pids: Arc<Mutex<BTreeSet<u32>>>,
}

impl AdapterOpener for TrackingOpener {
    fn open(&self, spec: &AdapterSpec) -> DebugResult<Adapter> {
        let mut adapter = self.inner.open(spec)?;
        let Some(pid) = adapter.pid else {
            return Ok(adapter);
        };
        lock(&self.pids).insert(pid);
        let pids = Arc::clone(&self.pids);
        let close = Arc::clone(&adapter.close);
        adapter.close = Arc::new(move || {
            close();
            lock(&pids).remove(&pid);
        });
        Ok(adapter)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn text_ok(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.contains('\0')
}

fn check_launch(request: &DebugLaunchRequest) -> DebugResult<()> {
    if !text_ok(&request.folder, MAX_TEXT)
        || !text_ok(&request.root, MAX_TEXT)
        || !text_ok(&request.app_id, 200)
        || !text_ok(&request.name, 500)
        || !request.args.is_object()
    {
        return Err(ServiceError::new("The debug configuration is not valid."));
    }
    Ok(())
}

fn check_items(items: &[SourceBreakpoint]) -> DebugResult<()> {
    if items.len() > MAX_ITEMS || items.iter().any(|item| item.line < 1) {
        return Err(ServiceError::new("The breakpoints are not valid."));
    }
    Ok(())
}

/// Splits text into chunks of at most `OUTPUT_CHUNK_CHARS` characters.
fn chunks_of(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(OUTPUT_CHUNK_CHARS)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

/// The debug service: owns the sessions and the breakpoint store, and forwards events to listeners.
pub struct DebugSessions {
    sessions: Arc<Mutex<HashMap<String, DebugSession>>>,
    folders: Arc<Mutex<HashMap<String, String>>>,
    listeners: Arc<Mutex<Vec<Listener>>>,
    seqs: Arc<Mutex<HashMap<String, u64>>>,
    pids: Arc<Mutex<BTreeSet<u32>>>,
    opener: Arc<dyn AdapterOpener>,
    store: Arc<BreakpointStore>,
    counter: AtomicU64,
}

impl DebugSessions {
    /// A service that opens adapters with `opener` and keeps breakpoints in `store`.
    pub fn new(opener: Arc<dyn AdapterOpener>, store: Arc<BreakpointStore>) -> Self {
        let pids = Arc::new(Mutex::new(BTreeSet::new()));
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            folders: Arc::new(Mutex::new(HashMap::new())),
            listeners: Arc::new(Mutex::new(Vec::new())),
            seqs: Arc::new(Mutex::new(HashMap::new())),
            opener: Arc::new(TrackingOpener {
                inner: opener,
                pids: Arc::clone(&pids),
            }),
            pids,
            store,
            counter: AtomicU64::new(1),
        }
    }

    /// Adds a listener for session, output, breakpoint and Hot Reload events.
    pub fn on_event(&self, listener: Listener) {
        lock(&self.listeners).push(listener);
    }

    /// True while any session is open.
    pub fn running(&self) -> bool {
        !lock(&self.sessions).is_empty()
    }

    /// Process ids of adapters that were started and not yet closed.
    pub fn adapter_pids(&self) -> Vec<u32> {
        lock(&self.pids).iter().copied().collect()
    }

    /// Breakpoints and exception choices saved for a folder.
    pub fn saved(&self, folder: &str) -> DebugResult<SavedBreakpoints> {
        self.store.get(folder)
    }

    /// Writes pending breakpoint changes now.
    pub fn flush(&self) {
        self.store.flush();
    }

    fn deps(&self) -> SessionDeps {
        let emit_listeners = Arc::clone(&self.listeners);
        let emit_folders = Arc::clone(&self.folders);
        let seqs = Arc::clone(&self.seqs);
        let output_listeners = Arc::clone(&self.listeners);
        let done_sessions = Arc::clone(&self.sessions);
        let done_folders = Arc::clone(&self.folders);
        SessionDeps {
            open: Arc::clone(&self.opener),
            emit: Arc::new(move |event| {
                if let DebugEvent::Session(snapshot) = &event {
                    if snapshot.state == crate::model::SessionState::Ended {
                        lock(&emit_folders).remove(&snapshot.id);
                    } else {
                        lock(&emit_folders).insert(snapshot.id.clone(), snapshot.folder.clone());
                    }
                }
                let listeners: Vec<Listener> = lock(&emit_listeners).clone();
                for listener in listeners {
                    listener(event.clone());
                }
            }),
            output: Arc::new(move |app_id, category: OutputCategory, text| {
                for chunk in chunks_of(text) {
                    let seq = {
                        let mut seqs = lock(&seqs);
                        let next = seqs.get(app_id).copied().unwrap_or(0) + 1;
                        seqs.insert(app_id.to_string(), next);
                        next
                    };
                    let event = DebugEvent::Output {
                        app_id: app_id.to_string(),
                        text: chunk,
                        category,
                        seq,
                    };
                    let listeners: Vec<Listener> = lock(&output_listeners).clone();
                    for listener in listeners {
                        listener(event.clone());
                    }
                }
            }),
            done: Arc::new(move |id| {
                lock(&done_sessions).remove(id);
                lock(&done_folders).remove(id);
            }),
        }
    }

    fn next_id(&self) -> String {
        format!(
            "debug-{}-{}",
            std::process::id(),
            self.counter.fetch_add(1, Ordering::SeqCst)
        )
    }

    fn find(&self, id: &str) -> DebugResult<DebugSession> {
        lock(&self.sessions)
            .get(id)
            .cloned()
            .ok_or_else(|| ServiceError::new("That debug session has ended."))
    }

    fn session_id(id: &str) -> DebugResult<&str> {
        if text_ok(id, 100) {
            Ok(id)
        } else {
            Err(ServiceError::new("Select a debug session."))
        }
    }

    /// Starts a session. Saved breakpoints and exception choices fill in what the request leaves out.
    pub fn start(&self, mut request: DebugLaunchRequest) -> DebugResult<SessionSnapshot> {
        check_launch(&request)?;
        let saved = self.store.get(&request.folder)?;
        if request.breakpoints.is_empty() {
            request.breakpoints = saved.files;
        }
        if request.exceptions.is_empty() {
            request.exceptions = saved.exceptions;
        }
        let id = self.next_id();
        lock(&self.folders).insert(id.clone(), request.folder.clone());
        let session = DebugSession::new(id.clone(), request, self.deps());
        lock(&self.sessions).insert(id.clone(), session.clone());
        match session.start() {
            Ok(snapshot) => Ok(snapshot),
            Err(error) => {
                lock(&self.folders).remove(&id);
                lock(&self.sessions).remove(&id);
                Err(error)
            }
        }
    }

    /// Sends a control to a session.
    pub fn control(&self, session_id: &str, control: DebugControl) -> DebugResult<()> {
        self.find(Self::session_id(session_id)?)?.control(control)
    }

    /// Saves the breakpoints of one file and applies them to the live sessions of the folder (or to one session).
    pub fn set_breakpoints(
        &self,
        session_id: Option<&str>,
        folder: &str,
        file: &str,
        items: Vec<SourceBreakpoint>,
    ) -> DebugResult<()> {
        if !text_ok(folder, MAX_TEXT) || !text_ok(file, 2048) {
            return Err(ServiceError::new("The breakpoints are not valid."));
        }
        check_items(&items)?;
        self.store.set_file(folder, file, items.clone())?;
        let live = match session_id {
            Some(id) => lock(&self.folders).contains_key(id),
            None => lock(&self.folders).values().any(|value| value == folder),
        };
        if !live {
            return Ok(());
        }
        for session in self.targets(session_id, Some(folder))? {
            session.set_breakpoints(file, items.clone());
        }
        Ok(())
    }

    /// Saves the exception choices of a folder (when given) and applies them to the live sessions.
    pub fn set_exceptions(
        &self,
        session_id: Option<&str>,
        filters: Vec<ExceptionFilter>,
        folder: Option<&str>,
    ) -> DebugResult<()> {
        if filters.iter().any(|filter| !text_ok(&filter.id, 100)) {
            return Err(ServiceError::new("The exception settings are not valid."));
        }
        if let Some(folder) = folder {
            let enabled: Vec<String> = filters
                .iter()
                .filter(|filter| filter.enabled)
                .map(|filter| filter.id.clone())
                .collect();
            self.store.set_exceptions(folder, enabled)?;
        }
        let live = match session_id {
            Some(id) => lock(&self.folders).contains_key(id),
            None => !lock(&self.folders).is_empty(),
        };
        if !live {
            return Ok(());
        }
        for session in self.targets(session_id, None)? {
            session.set_exceptions(filters.clone());
        }
        Ok(())
    }

    /// The sessions a change applies to: the named one, or every session of the folder (or of all folders).
    fn targets(
        &self,
        session_id: Option<&str>,
        folder: Option<&str>,
    ) -> DebugResult<Vec<DebugSession>> {
        if let Some(id) = session_id {
            return Ok(vec![self.find(Self::session_id(id)?)?]);
        }
        let ids: Vec<String> = lock(&self.folders)
            .iter()
            .filter(|(_, value)| folder.is_none_or(|wanted| value.as_str() == wanted))
            .map(|(id, _)| id.clone())
            .collect();
        Ok(ids
            .iter()
            .filter_map(|id| lock(&self.sessions).get(id).cloned())
            .collect())
    }

    /// One page of the stack of a session.
    pub fn stack(&self, session_id: &str, start: i64) -> DebugResult<StackPage> {
        if start < 0 {
            return Err(ServiceError::new("Choose where the stack starts."));
        }
        self.find(Self::session_id(session_id)?)?.stack(start)
    }

    /// The scopes of a frame.
    pub fn scopes(&self, session_id: &str, frame_id: i64) -> DebugResult<Vec<ScopeInfo>> {
        if frame_id < 0 {
            return Err(ServiceError::new("Select a stack frame."));
        }
        self.find(Self::session_id(session_id)?)?.scopes(frame_id)
    }

    /// One page of variables of a reference.
    pub fn variables(
        &self,
        session_id: &str,
        reference: i64,
        start: i64,
    ) -> DebugResult<VariablePage> {
        if reference < 0 || start < 0 {
            return Err(ServiceError::new("Select a variable."));
        }
        self.find(Self::session_id(session_id)?)?
            .variables(reference, start)
    }

    /// Evaluates an expression in a frame of a session.
    pub fn evaluate(
        &self,
        session_id: &str,
        frame_id: Option<i64>,
        expression: &str,
        context: EvalContext,
    ) -> DebugResult<EvalResult> {
        if expression.trim().is_empty()
            || expression.len() > VALUE_BYTES
            || frame_id.is_some_and(|frame| frame < 0)
        {
            return Err(ServiceError::new("Type an expression to evaluate."));
        }
        Ok(self
            .find(Self::session_id(session_id)?)?
            .evaluate(frame_id, expression, context))
    }

    /// Stops one session.
    pub fn close(&self, session_id: &str) -> DebugResult<()> {
        let session = lock(&self.sessions).get(session_id).cloned();
        match session {
            Some(session) => session.stop(),
            None => Ok(()),
        }
    }

    /// Stops every session.
    pub fn close_all(&self) -> DebugResult<()> {
        let all: Vec<DebugSession> = lock(&self.sessions).values().cloned().collect();
        for session in all {
            session.stop()?;
        }
        Ok(())
    }

    /// Stops every session, kills adapter processes that did not close, and writes saved breakpoints.
    pub fn dispose(&self) -> DebugResult<()> {
        self.close_all()?;
        let survivors = self.adapter_pids();
        for pid in survivors {
            let _ = kill_run_tree(pid);
        }
        self.store.flush();
        Ok(())
    }
}
