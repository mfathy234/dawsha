//! The supervisor loop: admits one window at a time and streams session screens to it.
//! A newer window revokes the older one; sessions keep running while no window is connected.

use crate::folder_checks::FolderChecks;
use crate::pane_env::{
    control_environment, ground_environment, new_pane_token, pane_environment, Launch,
    CLAUDE_HOME_VAR,
};
use crate::recording;
use crate::session::{Session, SpawnSpec};
use dawsha_core::conn::Conn;
use dawsha_core::handshake::{Credential, Gate};
use dawsha_core::ids::{IdGen, SessionId};
use dawsha_core::message::Message;
use dawsha_core::message::TerminalEventData;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::recording::RecordingEntry;
use dawsha_recordings::Recorder;
use dawsha_terminal::osc::OscEvent;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// One end of a connection. Both ends share the stream: `&Stream` reads and writes, so the reader
/// thread and the writer can each hold one.
pub struct Half(std::sync::Arc<Stream>);

impl io::Read for Half {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl io::Write for Half {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

/// The reading and writing ends of a window's connection, and the generation it was given.
pub type Connection = (Conn<Half, io::Sink>, Conn<io::Empty, Half>, u64);

fn halves(stream: Stream) -> (Half, Half) {
    let shared = std::sync::Arc::new(stream);
    (Half(shared.clone()), Half(shared))
}

/// Largest frame either side accepts (a full screen snapshot fits easily, and so does the largest image).
pub const MAX_FRAME: usize = 9 * 1024 * 1024;
/// Protocol version spoken by this build.
pub const PROTOCOL: u16 = 2;
const TICK: Duration = Duration::from_millis(16);
/// The most history lines one `ReadTail` answers.
const MOST_TAIL_LINES: usize = 2_000;

enum Event {
    Client(u64, Conn<io::Empty, Half>),
    Msg(u64, Message),
    Gone(u64),
    /// A session printed just after it was typed into: the tick that follows passes it on.
    Echo,
}

/// Runs the supervisor until every session has exited and no window has been connected for `idle_exit`.
pub fn serve(name: &str, credential: Credential, idle_exit: Duration) -> io::Result<()> {
    serve_with_protocol(name, credential, idle_exit, PROTOCOL)
}

/// Runs the supervisor and saves its credential once the pipe is its own, so a second one that cannot
/// have the pipe never replaces the key of the one that runs.
pub fn serve_and_save(name: &str, credential: Credential, idle_exit: Duration) -> io::Result<()> {
    let listener = listen(name)?;
    crate::paths::save_credential(&credential)?;
    run(listener, credential, idle_exit, PROTOCOL);
    Ok(())
}

fn listen(name: &str) -> io::Result<interprocess::local_socket::Listener> {
    #[cfg(target_os = "macos")]
    let plain = name;
    let name = dawsha_core::socket_name::private(name)?;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let socket = std::path::Path::new(dawsha_core::socket_name::ROOT).join(&name);
        let lock = socket.with_file_name(format!("{plain}.lock"));
        dawsha_core::local_socket::listen(&socket, &lock, || {
            let listener = ListenerOptions::new()
                .name(name.as_str().to_ns_name::<GenericNamespaced>()?)
                .create_sync()?;
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
            Ok(listener)
        })
    }
    #[cfg(not(target_os = "macos"))]
    ListenerOptions::new()
        .name(name.as_str().to_ns_name::<GenericNamespaced>()?)
        .create_sync()
}

fn run(
    listener: interprocess::local_socket::Listener,
    credential: Credential,
    idle_exit: Duration,
    version: u16,
) {
    let (tx, rx) = mpsc::channel();
    let mut supervisor = Supervisor::new();
    supervisor.events = Some(tx.clone());
    std::thread::spawn(move || accept_loop(listener, Gate::new(credential, version), tx));
    supervisor.run(rx, idle_exit);
}

/// Runs a supervisor using the supplied protocol version.
pub fn serve_with_protocol(
    name: &str,
    credential: Credential,
    idle_exit: Duration,
    version: u16,
) -> io::Result<()> {
    run(listen(name)?, credential, idle_exit, version);
    Ok(())
}

fn accept_loop(listener: interprocess::local_socket::Listener, gate: Gate, tx: Sender<Event>) {
    let gate = std::sync::Arc::new(std::sync::Mutex::new(gate));
    for stream in listener.incoming().filter_map(Result::ok) {
        // Each handshake runs on its own thread, so a client that connects and never says hello
        // cannot keep the next window from connecting.
        let (gate, tx) = (gate.clone(), tx.clone());
        std::thread::spawn(move || handshake(stream, &gate, tx));
    }
}

/// How long a client has to begin its hello.
#[cfg(any(windows, unix))]
const HELLO_TIME: Duration = Duration::from_secs(10);

#[cfg(all(test, unix))]
mod hello_tests {
    use super::*;

    #[test]
    fn silent_hello_expires() {
        let name = format!("dawsha-supervisor-hello-test-{}", std::process::id());
        let listener = listen(&name).unwrap();
        let _silent = Stream::connect(
            dawsha_core::socket_name::private(&name)
                .unwrap()
                .to_ns_name::<GenericNamespaced>()
                .unwrap(),
        )
        .unwrap();
        let stream = listener.accept().unwrap();
        let (events, _) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        std::thread::spawn(move || {
            let gate = std::sync::Mutex::new(Gate::new(Credential([0; 32]), PROTOCOL));
            handshake(stream, &gate, events);
            finished.send(()).unwrap();
        });
        assert!(done
            .recv_timeout(HELLO_TIME + Duration::from_secs(3))
            .is_ok());
    }
}

fn handshake(stream: Stream, gate: &std::sync::Mutex<Gate>, tx: Sender<Event>) {
    #[cfg(unix)]
    if stream.set_recv_timeout(Some(HELLO_TIME)).is_err() {
        return;
    }
    #[cfg(windows)]
    {
        let Stream::NamedPipe(pipe) = &stream;
        if !dawsha_winsafe::pipe::has_data_before(pipe, Instant::now() + HELLO_TIME) {
            return;
        }
    }
    let (recv, send) = halves(stream);
    #[cfg(unix)]
    let shared = recv.0.clone();
    let mut reader = Conn::new(recv, io::sink(), MAX_FRAME);
    let writer = Conn::new(io::empty(), send, MAX_FRAME);
    let Ok(Some(Message::Hello {
        version,
        credential,
    })) = reader.recv()
    else {
        return;
    };
    #[cfg(unix)]
    if shared.set_recv_timeout(None).is_err() {
        return;
    }
    let admitted = gate.lock().map(|mut g| g.admit(version, &credential));
    let Ok(Ok(generation)) = admitted else {
        crate::paths::log("refused a window: wrong version or credential");
        return;
    };
    if tx.send(Event::Client(generation, writer)).is_ok() {
        read_loop(generation, reader, tx);
    }
}

fn read_loop(generation: u64, mut reader: Conn<Half, io::Sink>, tx: Sender<Event>) {
    while let Ok(Some(message)) = reader.recv() {
        if tx.send(Event::Msg(generation, message)).is_err() {
            return;
        }
    }
    let _ = tx.send(Event::Gone(generation));
}

struct Supervisor {
    /// Where a session says it has printed an echo.
    events: Option<mpsc::Sender<Event>>,
    sessions: BTreeMap<SessionId, Session>,
    commands: BTreeMap<SessionId, String>,
    terminal_progress: BTreeMap<SessionId, (u8, u8)>,
    launches: BTreeMap<SessionId, Launch>,
    tokens: BTreeMap<SessionId, PaneToken>,
    /// Put in every session's environment, so what it leaves running can be told apart.
    mark: Option<String>,
    /// The Claude config folder of each session that has its own account.
    claude_homes: BTreeMap<SessionId, String>,
    /// The sessions that run a plain shell; only their folder is followed.
    shells: BTreeSet<SessionId>,
    folders: FolderChecks,
    ids: IdGenHolder,
    client: Option<(u64, Conn<io::Empty, Half>)>,
    recorder: Recorder,
    recording_folder: PathBuf,
    /// The connected window reads messages 33 and up.
    rich: bool,
    /// The connected window reads `ClaudeHome`.
    reads_homes: bool,
    /// The cell size the last window that wanted images gave; programs' images are kept while it is set.
    cell_pixels: Option<(u16, u16)>,
    /// The terminal's text and ground colours, as the window last said.
    colors: Option<(u32, u32)>,
    /// When the recording limits were last read, and the clean-up last run with which.
    sweep: recording::Sweep,
}

struct IdGenHolder(IdGen);
impl Default for IdGenHolder {
    fn default() -> Self {
        Self(IdGen::starting_after(0))
    }
}

/// Said when a terminal that cannot take line breaks got several lines.
const JOINED: &str = "Sent as one line. This terminal can't take line breaks.";

fn started_message(session: SessionId, launch: &Launch) -> Message {
    Message::Started {
        session,
        pid: launch.pid,
        started_at: launch.started_at,
        cwd: launch.cwd.clone(),
    }
}

fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Supervisor {
    fn new() -> Self {
        let folder = recording::default_folder();
        Self {
            events: None,
            sessions: BTreeMap::new(),
            commands: BTreeMap::new(),
            terminal_progress: BTreeMap::new(),
            launches: BTreeMap::new(),
            tokens: BTreeMap::new(),
            mark: dawsha_winsafe::leftovers::own_mark(),
            claude_homes: BTreeMap::new(),
            shells: BTreeSet::new(),
            folders: FolderChecks::new(Arc::new(crate::paths::existing_folder)),
            ids: IdGenHolder::default(),
            client: None,
            recorder: recording::new_recorder(folder.clone()),
            recording_folder: folder,
            rich: false,
            reads_homes: false,
            cell_pixels: None,
            colors: None,
            sweep: recording::Sweep::default(),
        }
    }

    fn run(mut self, rx: Receiver<Event>, idle_exit: Duration) {
        self.run_until_idle(rx, idle_exit);
        recording::note(self.recorder.close_all());
    }

    fn run_until_idle(&mut self, rx: Receiver<Event>, idle_exit: Duration) {
        let mut alone_since = Instant::now();
        loop {
            match rx.recv_timeout(TICK) {
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while let Ok(event) = rx.try_recv() {
                self.handle(event);
            }
            self.tick();
            if self.client.is_some() || !self.sessions.is_empty() {
                alone_since = Instant::now();
            } else if alone_since.elapsed() >= idle_exit {
                return;
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Client(generation, writer) => self.attach(generation, writer),
            Event::Gone(generation) if self.live() == Some(generation) => self.client = None,
            Event::Gone(_) => {}
            Event::Msg(generation, message) if self.live() == Some(generation) => {
                self.on_message(message)
            }
            Event::Msg(..) => {}
            Event::Echo => {}
        }
    }

    fn live(&self) -> Option<u64> {
        self.client.as_ref().map(|(g, _)| *g)
    }

    fn attach(&mut self, generation: u64, writer: Conn<io::Empty, Half>) {
        if let Some((_, mut old)) = self.client.take() {
            let _ = old.send(&Message::Bye);
        }
        self.client = Some((generation, writer));
        self.rich = false;
        self.reads_homes = false;
        let mut out = vec![Message::Welcome { generation }];
        for (id, session) in &mut self.sessions {
            let bytes = session.pump();
            recording::note(self.recorder.output(&recording::key(*id), &bytes));
            for event in session.take_osc_events() {
                match event {
                    OscEvent::Progress { state, percent } => {
                        store_progress(&mut self.terminal_progress, *id, state, percent);
                    }
                    OscEvent::Directory(folder) => {
                        if self.shells.contains(id) {
                            self.folders.request(*id, folder);
                        }
                    }
                    OscEvent::CommandFinished { .. } => {}
                }
            }
            let command = self.commands.get(id).cloned().unwrap_or_default();
            out.push(Message::Info {
                session: *id,
                command,
            });
            if let Some(launch) = self.launches.get(id) {
                out.push(started_message(*id, launch));
            }
            if let Some(token) = self.tokens.get(id) {
                out.push(Message::PaneToken {
                    session: *id,
                    token: token.clone(),
                });
            }
            out.push(Message::Snapshot(session.snapshot(generation)));
            if let Some((state, percent)) = self.terminal_progress.get(id) {
                out.push(Message::TerminalEvent {
                    session: *id,
                    event: TerminalEventData::Progress {
                        state: *state,
                        percent: *percent,
                    },
                });
            }
            if let Some(links) = session.take_links() {
                // A window that has not said what it reads gets no image runs.
                out.push(Message::Links {
                    session: *id,
                    links: web_links(links),
                });
            }
            out.push(Message::RecordingPaused {
                session: *id,
                paused: self.recorder.is_paused(&recording::key(*id)),
            });
        }
        self.send_all(out);
    }

    fn type_into(&mut self, session: SessionId, bytes: &[u8]) {
        if let Some(s) = self.sessions.get_mut(&session) {
            let was_scrolled = s.display_offset() > 0;
            // A write error means the program has exited; tick reports that.
            let _ = s.type_input(bytes);
            if was_scrolled {
                self.send_all(vec![Message::Scrolled { session, offset: 0 }]);
            }
        }
        let typed = String::from_utf8_lossy(bytes);
        recording::note(self.recorder.input(&recording::key(session), &typed));
    }

    fn on_message(&mut self, message: Message) {
        let generation = self.live().unwrap_or(0);
        match message {
            Message::Welcome { generation: asked } => self.features(asked),
            Message::TerminalColors { text, ground } => {
                self.colors = Some((text, ground));
                for session in self.sessions.values_mut() {
                    session.set_colors(self.colors);
                }
            }
            Message::ClearHistory { session } => {
                if let Some(kept) = self.sessions.get_mut(&session) {
                    kept.clear_history();
                    self.send_all(vec![Message::Scrolled { session, offset: 0 }]);
                }
            }
            Message::ReadHistory { session, request } => {
                let (rows, screen_top, offset) = self
                    .sessions
                    .get(&session)
                    .map_or_else(Default::default, Session::history);
                self.send_all(vec![Message::History {
                    request,
                    screen_top,
                    offset,
                    rows,
                }]);
            }
            Message::Input { session, bytes } => self.type_into(session, &bytes),
            Message::PasteText { session, text } => {
                if let Some(bytes) = self.sessions.get(&session).map(|s| s.insertion(&text)) {
                    let flattened =
                        text.trim().contains(['\n', '\r']) && !bytes.starts_with(b"\x1b[200~");
                    self.type_into(session, &bytes);
                    if flattened {
                        let text = JOINED.to_string();
                        self.send_all(vec![Message::Notice { text }]);
                    }
                }
            }
            Message::Paste { session, text } => {
                if let Some(bytes) = self.sessions.get(&session).map(|s| s.paste(&text)) {
                    self.type_into(session, &bytes);
                }
            }
            Message::Mouse { session, input } => {
                if let Some(s) = self.sessions.get_mut(&session) {
                    // A write error means the program has exited; tick reports that.
                    let _ = s.mouse(&input);
                }
            }
            Message::Scroll { session, lines } => {
                if let Some(s) = self.sessions.get_mut(&session) {
                    s.scroll(lines);
                    let offset = u32::try_from(s.display_offset()).unwrap_or(u32::MAX);
                    self.send_all(vec![Message::Scrolled { session, offset }]);
                }
            }
            Message::Resize {
                session,
                cols,
                rows,
            } => {
                if let Some(s) = self.sessions.get_mut(&session) {
                    // The window is told when the screen has the new size (see `tick`).
                    if s.resize(cols, rows).is_err() {
                        let snapshot = s.snapshot(generation);
                        self.send_all(vec![Message::Snapshot(snapshot)]);
                    }
                }
            }
            Message::Spawn {
                program,
                args,
                cols,
                rows,
                cwd,
            } => {
                crate::paths::log(&format!(
                    "spawn from window {generation}: {program} {args:?} {cols}x{rows} in {cwd:?}"
                ));
                let spec = SpawnSpec {
                    program,
                    args,
                    cwd: None,
                    env: vec![],
                    cols,
                    rows,
                };
                self.spawn(generation, spec, &cwd, None, None);
            }
            Message::SpawnAsk {
                request,
                program,
                args,
                cols,
                rows,
                cwd,
            } => {
                let spec = SpawnSpec {
                    program,
                    args,
                    cwd: None,
                    env: vec![],
                    cols,
                    rows,
                };
                self.spawn(generation, spec, &cwd, Some(request), None);
            }
            Message::SpawnAs {
                request,
                program,
                args,
                cols,
                rows,
                cwd,
                claude_home,
            } => {
                let spec = SpawnSpec {
                    program,
                    args,
                    cwd: None,
                    env: vec![],
                    cols,
                    rows,
                };
                self.spawn(generation, spec, &cwd, request, Some(claude_home));
            }
            Message::Kill { session } => {
                if let Some(s) = self.sessions.get_mut(&session) {
                    s.kill();
                }
            }
            Message::SetRecording { enabled, folder } => self.set_recording(enabled, &folder),
            Message::ListRecordings => {
                let entries = self.recording_entries();
                self.send_all(vec![Message::Recordings { entries }]);
            }
            Message::DeleteRecordings { ids } => {
                let removed =
                    recording::delete(&self.recording_folder, &self.live_recordings(), &ids);
                self.send_all(vec![Message::Deleted { removed }]);
            }
            Message::ReadTail {
                session,
                lines,
                request,
            } => {
                let lines =
                    usize::try_from(lines).map_or(MOST_TAIL_LINES, |n| n.min(MOST_TAIL_LINES));
                let text = self
                    .sessions
                    .get(&session)
                    .map_or_else(String::new, |s| s.tail(lines));
                self.send_all(vec![Message::Tail { request, text }]);
            }
            Message::SetRecordingPaused { session, paused } => {
                let result = self.recorder.set_paused(&recording::key(session), paused);
                match result {
                    Ok(paused) => self.send_all(vec![Message::RecordingPaused { session, paused }]),
                    Err(error) => self.send_all(vec![Message::Notice {
                        text: format!("Could not change recording pause state: {error}"),
                    }]),
                }
            }
            Message::SetRecordingTitle { session, title } => {
                let key = recording::key(session);
                // A renamed session that is not recorded has no title to keep.
                if self.recorder.is_paused(&key).is_none() {
                    return;
                }
                let error = self
                    .recorder
                    .set_title(&key, &title)
                    .err()
                    .map(|error| error.to_string());
                self.send_all(vec![Message::RecordingTitleResult {
                    session,
                    title,
                    error,
                }]);
            }
            _ => {}
        }
    }

    /// The window said what it reads: answer, and send the images still on its sessions' screens.
    fn features(&mut self, asked: u64) {
        let Some((images, width, height)) = dawsha_core::message::read_features(asked) else {
            return;
        };
        self.rich = true;
        self.reads_homes = asked & dawsha_core::message::FEATURE_ACCOUNTS != 0;
        self.cell_pixels = images.then_some((width, height));
        let mut out = vec![Message::Welcome {
            generation: dawsha_core::message::FEATURES
                | dawsha_core::message::FEATURE_CLEAR_HISTORY
                | dawsha_core::message::FEATURE_COLORS
                | dawsha_core::message::FEATURE_ACCOUNTS
                | dawsha_core::message::PASTES,
        }];
        if self.reads_homes {
            out.extend(
                self.claude_homes
                    .iter()
                    .map(|(session, folder)| Message::ClaudeHome {
                        session: *session,
                        folder: folder.clone(),
                    }),
            );
        }
        for (id, session) in &mut self.sessions {
            out.push(Message::MouseMode {
                session: *id,
                mode: session.mouse_mode(),
            });
            session.set_images(self.cell_pixels);
            session.take_new_pictures();
            out.extend(session.pictures().map(|(number, picture)| Message::Image {
                session: *id,
                id: *number,
                picture: picture.clone(),
            }));
            // The links are sent again, with the image runs a window that wants them can now have.
            session.forget_links();
            if let Some(links) = session.take_links() {
                out.push(Message::Links {
                    session: *id,
                    links,
                });
            }
        }
        self.send_all(out);
    }

    fn set_recording(&mut self, enabled: bool, folder: &str) {
        let root = if folder.is_empty() {
            recording::default_folder()
        } else {
            PathBuf::from(folder)
        };
        if !root.is_absolute() {
            let text = format!(
                "The recordings folder {folder} is not a full path, so recording was not changed."
            );
            self.send_all(vec![Message::Notice { text }]);
            return;
        }
        if root != self.recording_folder {
            recording::note(self.recorder.close_all());
            self.recorder = recording::new_recorder(root.clone());
            self.recording_folder = root;
        }
        if !enabled {
            recording::note(self.recorder.close_all());
        }
        self.recorder.set_enabled(enabled);
    }

    fn live_recordings(&self) -> std::collections::HashSet<String> {
        self.recorder.active_ids()
    }

    fn recording_entries(&self) -> Vec<RecordingEntry> {
        recording::list(Path::new(&self.recording_folder), &self.live_recordings())
    }

    /// Says why nothing was started, and answers the request when there was one.
    fn not_started(&mut self, text: String, ask_request: Option<u64>) {
        let mut messages = vec![Message::Notice { text }];
        messages.extend(ask_request.map(|request| Message::SpawnAskResult {
            request,
            session: None,
        }));
        self.send_all(messages);
    }

    fn spawn(
        &mut self,
        generation: u64,
        spec: SpawnSpec,
        cwd: &str,
        ask_request: Option<u64>,
        claude_home: Option<String>,
    ) {
        let folder = (!cwd.is_empty()).then(|| std::path::PathBuf::from(cwd));
        if let Some(dir) = folder.as_ref().filter(|d| !d.is_dir()) {
            let text = format!(
                "The folder {} does not exist, so nothing was started.",
                dir.display()
            );
            self.not_started(text, ask_request);
            return;
        }
        if claude_home
            .as_deref()
            .is_some_and(|home| crate::paths::existing_folder(home).is_none())
        {
            let text = "The account's folder does not exist, so nothing was started.".to_string();
            self.not_started(text, ask_request);
            return;
        }
        let id = self.ids.0.next_id();
        let token = new_pane_token();
        let mut env = pane_environment(id);
        let mark = self.mark.clone();
        env.extend(mark.map(|mark| (dawsha_winsafe::leftovers::MARK.to_string(), mark)));
        env.extend(self.colors.map(|(_, ground)| ground_environment(ground)));
        env.extend(
            claude_home
                .clone()
                .map(|home| (CLAUDE_HOME_VAR.to_string(), home)),
        );
        match &token {
            Some(token) => {
                let own = std::env::current_exe().ok();
                env.extend(control_environment(
                    token,
                    own.as_deref().and_then(Path::parent),
                ));
            }
            None => crate::paths::log("no secure random source, so this pane has no agent secret"),
        }
        let spec = SpawnSpec {
            cwd: folder,
            env,
            ..spec
        };
        let command = std::iter::once(spec.program.as_str())
            .chain(spec.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        match Session::spawn(id, &spec) {
            Ok(mut session) => {
                session.set_images(self.cell_pixels);
                session.set_colors(self.colors);
                if let Some(events) = self.events.clone() {
                    session.on_echo(move || {
                        let _ = events.send(Event::Echo);
                    });
                }
                let snapshot = session.snapshot(generation);
                let cwd_text = cwd.to_string();
                recording::start(&mut self.recorder, id, &spec, &cwd_text);
                let launch = Launch {
                    pid: session.process_id().unwrap_or(0),
                    started_at: unix_millis(),
                    cwd: cwd.to_string(),
                };
                let started = started_message(id, &launch);
                if recording::agent_for(&spec) == "shell" {
                    self.shells.insert(id);
                } else {
                    session.fill_blank_rows();
                }
                self.sessions.insert(id, session);
                self.commands.insert(id, command.clone());
                self.launches.insert(id, launch);
                let mut out = Vec::new();
                if let Some(request) = ask_request {
                    out.push(Message::SpawnAskResult {
                        request,
                        session: Some(id),
                    });
                }
                out.extend([
                    Message::Info {
                        session: id,
                        command,
                    },
                    started,
                ]);
                if let Some(token) = token {
                    self.tokens.insert(id, token.clone());
                    out.push(Message::PaneToken { session: id, token });
                }
                if let Some(folder) = claude_home {
                    self.claude_homes.insert(id, folder.clone());
                    if self.reads_homes {
                        out.push(Message::ClaudeHome {
                            session: id,
                            folder,
                        });
                    }
                }
                out.push(Message::Snapshot(snapshot));
                self.send_all(out);
            }
            Err(e) => {
                crate::paths::log(&format!("could not start {}: {e}", spec.program));
                let text = format!(
                    "Could not start {}. Check that it is installed, or pick another shell in Settings.",
                    spec.program
                );
                self.not_started(text, ask_request);
            }
        }
    }

    fn tick(&mut self) {
        self.sweep.tick(&self.recording_folder, &self.recorder);
        let generation = self.live().unwrap_or(0);
        let mut out = Vec::new();
        let mut ended = Vec::new();
        for (id, session) in self.sessions.iter_mut() {
            let bytes = session.pump();
            if let Some((cols, rows)) = session.take_resized() {
                recording::note(self.recorder.resize(
                    &recording::key(*id),
                    u32::from(cols),
                    u32::from(rows),
                ));
                // The window learns the new size only from a whole screen; later changes to rows it does not know
                // would be lost.
                out.push(Message::Snapshot(session.snapshot(generation)));
            }
            let new_pictures = session.take_new_pictures();
            if self.rich {
                out.extend(
                    new_pictures
                        .into_iter()
                        .map(|(number, picture)| Message::Image {
                            session: *id,
                            id: number,
                            picture,
                        }),
                );
            }
            recording::note(self.recorder.output(&recording::key(*id), &bytes));
            for event in session.take_osc_events() {
                let event = match event {
                    OscEvent::Progress { state, percent } => {
                        store_progress(&mut self.terminal_progress, *id, state, percent);
                        TerminalEventData::Progress { state, percent }
                    }
                    OscEvent::CommandFinished {
                        exit_code,
                        duration_ms,
                        command,
                        folder,
                    } => TerminalEventData::CommandFinished {
                        exit_code,
                        duration_ms,
                        command,
                        folder,
                    },
                    OscEvent::Directory(folder) => {
                        if self.shells.contains(id) {
                            self.folders.request(*id, folder);
                        }
                        continue;
                    }
                };
                out.push(Message::TerminalEvent {
                    session: *id,
                    event,
                });
            }
            let delta = session.take_delta(generation);
            if let Some(mode) = self.rich.then(|| session.take_mouse_mode()).flatten() {
                out.push(Message::MouseMode { session: *id, mode });
            }
            // Links are read only after output or a redraw: walking every cell on every tick costs.
            let redrawn = !bytes.is_empty() || delta.is_some();
            out.extend(delta.map(Message::Delta));
            if let Some(links) = redrawn.then(|| session.take_links()).flatten() {
                let links = if self.rich { links } else { web_links(links) };
                out.push(Message::Links {
                    session: *id,
                    links,
                });
            }
            if let Some(code) = session.finished() {
                let mut bytes = session.pump();
                bytes.extend(session.take_held());
                recording::note(self.recorder.output(&recording::key(*id), &bytes));
                if let Some(delta) = session.take_delta(generation) {
                    out.push(Message::Delta(delta));
                }
                recording::note(
                    self.recorder
                        .stop(&recording::key(*id), code.map(i64::from)),
                );
                out.push(Message::Exit { session: *id, code });
                ended.push(*id);
            }
        }
        for (session, folder) in self.folders.answers() {
            if let Some(launch) = self.launches.get_mut(&session) {
                launch.cwd.clone_from(&folder);
                out.push(Message::TerminalEvent {
                    session,
                    event: TerminalEventData::Directory(folder),
                });
            }
        }
        recording::note(self.recorder.flush());
        for id in ended {
            if let Some(mut session) = self.sessions.remove(&id) {
                // The closing console does this on Windows.
                if let Some((pid, at)) = session.process_id().zip(session.ended_at()) {
                    std::thread::spawn(move || dawsha_winsafe::leftovers::end_session(pid, at));
                }
                if let Err(text) = session.cleanup_integration() {
                    out.push(Message::Notice { text });
                }
            }
            self.commands.remove(&id);
            self.launches.remove(&id);
            self.terminal_progress.remove(&id);
            self.tokens.remove(&id);
            self.claude_homes.remove(&id);
            self.shells.remove(&id);
            self.folders.forget(id);
        }
        if self.client.is_some() {
            self.send_all(out);
        }
    }

    fn send_all(&mut self, messages: Vec<Message>) {
        let Some((_, writer)) = self.client.as_mut() else {
            return;
        };
        for message in messages {
            if writer.send(&message).is_err() {
                self.client = None;
                return;
            }
        }
    }
}

fn web_links(
    mut links: Vec<dawsha_core::snapshot::LinkRun>,
) -> Vec<dawsha_core::snapshot::LinkRun> {
    links.retain(|link| !link.url.starts_with(dawsha_terminal::screen::IMAGE_SCHEME));
    links
}

fn store_progress(
    progress: &mut BTreeMap<SessionId, (u8, u8)>,
    id: SessionId,
    state: u8,
    percent: u8,
) {
    if state == 0 {
        progress.remove(&id);
    } else {
        progress.insert(id, (state, percent));
    }
}

/// Connects to a running supervisor and completes the handshake.
pub fn connect(name: &str, credential: Credential) -> io::Result<Connection> {
    connect_version(name, credential, PROTOCOL)
}

/// Connects to a running supervisor using the requested protocol version.
pub fn connect_version(name: &str, credential: Credential, version: u16) -> io::Result<Connection> {
    let stream = Stream::connect(
        dawsha_core::socket_name::private(name)?.to_ns_name::<GenericNamespaced>()?,
    )?;
    let (recv, send) = halves(stream);
    let mut reader = Conn::new(recv, io::sink(), MAX_FRAME);
    let mut writer = Conn::new(io::empty(), send, MAX_FRAME);
    writer
        .send(&Message::Hello {
            version,
            credential,
        })
        .map_err(io::Error::other)?;
    match reader.recv().map_err(io::Error::other)? {
        Some(Message::Welcome { generation }) => Ok((reader, writer, generation)),
        _ => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "supervisor refused the connection",
        )),
    }
}
