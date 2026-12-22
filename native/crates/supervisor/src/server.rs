//! The supervisor loop: admits one window at a time and streams session screens to it.
//! A newer window revokes the older one; sessions keep running while no window is connected.

use crate::pane_env::{pane_environment, Launch};
use crate::recording;
use crate::session::{Session, SpawnSpec};
use dawsha_core::conn::Conn;
use dawsha_core::handshake::{Credential, Gate};
use dawsha_core::ids::{IdGen, SessionId};
use dawsha_core::message::Message;
use dawsha_core::message::TerminalEventData;
use dawsha_core::recording::RecordingEntry;
use dawsha_recordings::Recorder;
use dawsha_terminal::osc::OscEvent;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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

/// Largest frame either side accepts (a full screen snapshot fits easily).
pub const MAX_FRAME: usize = 4 * 1024 * 1024;
/// Protocol version spoken by this build.
pub const PROTOCOL: u16 = 1;
const TICK: Duration = Duration::from_millis(16);

enum Event {
    Client(u64, Conn<io::Empty, Half>),
    Msg(u64, Message),
    Gone(u64),
}

/// Runs the supervisor until every session has exited and no window has been connected for `idle_exit`.
pub fn serve(name: &str, credential: Credential, idle_exit: Duration) -> io::Result<()> {
    let listener = ListenerOptions::new()
        .name(name.to_ns_name::<GenericNamespaced>()?)
        .create_sync()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || accept_loop(listener, Gate::new(credential, PROTOCOL), tx));
    Supervisor::new().run(rx, idle_exit);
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

fn handshake(stream: Stream, gate: &std::sync::Mutex<Gate>, tx: Sender<Event>) {
    let (recv, send) = halves(stream);
    let mut reader = Conn::new(recv, io::sink(), MAX_FRAME);
    let writer = Conn::new(io::empty(), send, MAX_FRAME);
    let Ok(Some(Message::Hello {
        version,
        credential,
    })) = reader.recv()
    else {
        return;
    };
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
    sessions: BTreeMap<SessionId, Session>,
    commands: BTreeMap<SessionId, String>,
    terminal_progress: BTreeMap<SessionId, (u8, u8)>,
    launches: BTreeMap<SessionId, Launch>,
    ids: IdGenHolder,
    client: Option<(u64, Conn<io::Empty, Half>)>,
    recorder: Recorder,
    recording_folder: PathBuf,
}

struct IdGenHolder(IdGen);
impl Default for IdGenHolder {
    fn default() -> Self {
        Self(IdGen::starting_after(0))
    }
}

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
            sessions: BTreeMap::new(),
            commands: BTreeMap::new(),
            terminal_progress: BTreeMap::new(),
            launches: BTreeMap::new(),
            ids: IdGenHolder::default(),
            client: None,
            recorder: recording::new_recorder(folder.clone()),
            recording_folder: folder,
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
                        if let Some(folder) = crate::paths::existing_folder(&folder) {
                            if let Some(launch) = self.launches.get_mut(id) {
                                launch.cwd = folder;
                            }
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
        }
        self.send_all(out);
    }

    fn on_message(&mut self, message: Message) {
        let generation = self.live().unwrap_or(0);
        match message {
            Message::Input { session, bytes } => {
                if let Some(s) = self.sessions.get_mut(&session) {
                    let was_scrolled = s.display_offset() > 0;
                    // A write error means the program has exited; tick reports that.
                    let _ = s.type_input(&bytes);
                    if was_scrolled {
                        self.send_all(vec![Message::Scrolled { session, offset: 0 }]);
                    }
                }
                let typed = String::from_utf8_lossy(&bytes);
                recording::note(self.recorder.input(&recording::key(session), &typed));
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
                    if s.resize(cols, rows).is_ok() {
                        recording::note(self.recorder.resize(
                            &recording::key(session),
                            u32::from(cols),
                            u32::from(rows),
                        ));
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
                self.spawn(generation, spec, &cwd);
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
            _ => {}
        }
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

    fn spawn(&mut self, generation: u64, spec: SpawnSpec, cwd: &str) {
        let folder = (!cwd.is_empty()).then(|| std::path::PathBuf::from(cwd));
        if let Some(dir) = folder.as_ref().filter(|d| !d.is_dir()) {
            let text = format!(
                "The folder {} does not exist, so nothing was started.",
                dir.display()
            );
            self.send_all(vec![Message::Notice { text }]);
            return;
        }
        let id = self.ids.0.next_id();
        let spec = SpawnSpec {
            cwd: folder,
            env: pane_environment(id),
            ..spec
        };
        let command = std::iter::once(spec.program.as_str())
            .chain(spec.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        match Session::spawn(id, &spec) {
            Ok(mut session) => {
                let snapshot = session.snapshot(generation);
                let cwd_text = cwd.to_string();
                recording::start(&mut self.recorder, id, &spec, &command, &cwd_text);
                let launch = Launch {
                    pid: session.process_id().unwrap_or(0),
                    started_at: unix_millis(),
                    cwd: cwd.to_string(),
                };
                let started = started_message(id, &launch);
                self.sessions.insert(id, session);
                self.commands.insert(id, command.clone());
                self.launches.insert(id, launch);
                self.send_all(vec![
                    Message::Info {
                        session: id,
                        command,
                    },
                    started,
                    Message::Snapshot(snapshot),
                ]);
            }
            Err(e) => {
                crate::paths::log(&format!("could not start {}: {e}", spec.program));
                let text = format!(
                    "Could not start {}. Check that it is installed, or pick another shell in Settings.",
                    spec.program
                );
                self.send_all(vec![Message::Notice { text }]);
            }
        }
    }

    fn tick(&mut self) {
        let generation = self.live().unwrap_or(0);
        let mut out = Vec::new();
        let mut ended = Vec::new();
        for (id, session) in self.sessions.iter_mut() {
            let bytes = session.pump();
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
                        let Some(folder) = crate::paths::existing_folder(&folder) else {
                            continue;
                        };
                        TerminalEventData::Directory(folder)
                    }
                };
                out.push(Message::TerminalEvent {
                    session: *id,
                    event,
                });
            }
            if let Some(delta) = session.take_delta(generation) {
                out.push(Message::Delta(delta));
            }
            if let Some(code) = session.exit_code() {
                let bytes = session.pump();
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
        recording::note(self.recorder.flush());
        for id in ended {
            if let Some(mut session) = self.sessions.remove(&id) {
                if let Err(text) = session.cleanup_integration() {
                    out.push(Message::Notice { text });
                }
            }
            self.commands.remove(&id);
            self.launches.remove(&id);
            self.terminal_progress.remove(&id);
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
    let stream = Stream::connect(name.to_ns_name::<GenericNamespaced>()?)?;
    let (recv, send) = halves(stream);
    let mut reader = Conn::new(recv, io::sink(), MAX_FRAME);
    let mut writer = Conn::new(io::empty(), send, MAX_FRAME);
    writer
        .send(&Message::Hello {
            version: PROTOCOL,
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
