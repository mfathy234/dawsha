//! Watches the pull request of each agent session on a worker thread. The devops watcher polls gh; the Fix CI prompt and the
//! guarded merge run here too, so no gh call runs on the window's thread. The window sends commands and reads the events
//! the worker sends back on its tick.

use dawsha_devops::cli::{Tools, QUICK_MS};
use dawsha_devops::real::RealCli;
use dawsha_devops::tasks::{build_fix_message, merge_watched};
use dawsha_devops::transport::CliReply;
use dawsha_devops::watch::WatchCheck;
use dawsha_devops::watcher::{PrWatcher, ProviderRead, WatchHost, WatchTarget, WatchUpdate};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long the worker waits for a command before it polls the watcher again.
const TICK: Duration = Duration::from_secs(2);

/// Work the window asks the worker to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchCommand {
    /// The sessions to watch now. The worker keeps the state of the ones that did not change.
    Sync(Vec<WatchTarget>),
    /// Reads one session's pull request again at once.
    Refresh(String),
    /// Builds the Fix CI prompt from the failed checks of one pull request.
    Fix {
        key: String,
        folder: String,
        number: u64,
        failed: Vec<WatchCheck>,
    },
    /// Merges one pull request with the merge command, once it is ready on the commit the window saw.
    Merge {
        key: String,
        folder: String,
        number: u64,
        head_sha: String,
        command: String,
    },
}

/// What the worker reports back.
#[derive(Clone, Debug)]
pub enum WatchEvent {
    Update(Box<WatchUpdate>),
    Fixed {
        key: String,
        result: Result<String, String>,
    },
    Merged {
        key: String,
        result: Result<String, String>,
    },
}

/// The window's end of the worker: commands go in, events come out.
pub struct WatchWorker {
    commands: Sender<WatchCommand>,
    events: Receiver<WatchEvent>,
}

impl WatchWorker {
    /// Creates an in-memory command channel for a host or window test that does not start the real provider worker.
    pub fn channel() -> (Self, Receiver<WatchCommand>) {
        let (commands, receiver) = channel();
        let (_events_tx, events) = channel();
        (Self { commands, events }, receiver)
    }

    /// Sends a command. Returns false when the worker has stopped.
    pub fn send(&self, command: WatchCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    /// The events waiting since the last call, oldest first.
    pub fn drain(&self) -> Vec<WatchEvent> {
        self.events.try_iter().collect()
    }
}

/// What the watcher needs from the outside world: gh, the clock, and the sink for updates.
struct WorkerHost {
    events: Sender<WatchEvent>,
    gh_override: Option<String>,
}

impl WatchHost for WorkerHost {
    fn run_gh(&self, cwd: &str, args: &[String]) -> CliReply {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        Tools::new(&RealCli, self.gh_override.as_deref()).gh(cwd, &refs, QUICK_MS)
    }

    fn read(&self, _target: &WatchTarget) -> Option<ProviderRead> {
        None
    }

    fn known(&self, folder: &str) -> Option<String> {
        (!folder.trim().is_empty()).then(|| folder.to_string())
    }

    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            })
    }

    fn visible(&self) -> bool {
        true
    }

    fn emit(&self, update: WatchUpdate) {
        let _ = self.events.send(WatchEvent::Update(Box::new(update)));
    }
}

/// Starts the worker thread. The error is the operating system's reason when the thread cannot start.
pub fn spawn(gh_override: Option<String>) -> Result<WatchWorker, String> {
    let (commands, command_rx) = channel();
    let (event_tx, events) = channel();
    let host = WorkerHost {
        events: event_tx.clone(),
        gh_override,
    };
    std::thread::Builder::new()
        .name("pr-watch".into())
        .spawn(move || run(command_rx, event_tx, host))
        .map_err(|error| format!("Could not start the pull request watcher: {error}"))?;
    Ok(WatchWorker { commands, events })
}

fn run(commands: Receiver<WatchCommand>, events: Sender<WatchEvent>, host: WorkerHost) {
    let gh_override = host.gh_override.clone();
    let tools = Tools::new(&RealCli, gh_override.as_deref());
    let mut watcher = PrWatcher::new(host);
    loop {
        match commands.recv_timeout(TICK) {
            Ok(command) => handle(&mut watcher, &tools, command, &events),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        watcher.tick();
    }
}

fn handle(
    watcher: &mut PrWatcher<WorkerHost>,
    tools: &Tools<'_>,
    command: WatchCommand,
    events: &Sender<WatchEvent>,
) {
    match command {
        WatchCommand::Sync(targets) => watcher.sync(&targets),
        WatchCommand::Refresh(key) => watcher.refresh(&key),
        WatchCommand::Fix {
            key,
            folder,
            number,
            failed,
        } => {
            let result = build_fix_message(tools, &folder, number, &failed);
            let _ = events.send(WatchEvent::Fixed { key, result });
        }
        WatchCommand::Merge {
            key,
            folder,
            number,
            head_sha,
            command,
        } => {
            let result = merge_watched(tools, &folder, number, &head_sha, &command);
            watcher.refresh(&key);
            let _ = events.send(WatchEvent::Merged { key, result });
        }
    }
}
