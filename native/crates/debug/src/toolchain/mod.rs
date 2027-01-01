//! The debugger toolchain: which debuggers are installed, installing and cancelling them, and which .NET debugger to use.

pub mod archive;
pub mod download;
pub mod manifest;
pub mod quarantine;

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use regex::Regex;

use crate::model::{DebugEvent, ToolchainId, ToolchainState, ToolchainStatus};
use download::{install_artifact, Fetcher, HttpsFetcher, InstallOptions, MARKER};
use manifest::{
    artifact_for, platform_key, spec_of, spec_on, this_arch, this_platform, ArchiveKind, Artifact,
    ToolSpec,
};
use quarantine::{system_xattr, Xattr};

/// Where an installed tool lives: the folder and the file to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainPlace {
    pub dir: PathBuf,
    pub entry: String,
}

/// What the launch builder needs from the toolchain.
pub trait Toolchain: Send + Sync {
    /// The state of one tool.
    fn status(&self, id: ToolchainId) -> ToolchainStatus;
    /// The folder and entry file of an installed tool, or None.
    fn location(&self, id: ToolchainId) -> Option<ToolchainPlace>;
    /// The .NET debugger to use: SharpDbg with a .NET 10+ runtime, otherwise netcoredbg where the platform has it.
    fn dotnet_debugger(&self) -> ToolchainId;
}

/// A local archive standing in for SharpDbg in tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeArchive {
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
}

/// Settings of the toolchain service.
#[derive(Clone)]
pub struct ToolchainOptions {
    /// The folder the debuggers install under.
    pub dir: PathBuf,
    pub fetcher: Arc<dyn Fetcher>,
    pub platform: String,
    pub arch: String,
    /// Major versions of the installed .NET runtimes; read once.
    pub dotnet_runtimes: Arc<dyn Fn() -> Vec<u32> + Send + Sync>,
    /// Test hook: every tool shows as installed.
    pub fake_installed: bool,
    /// Test hook: SharpDbg shows as missing and installs from this archive.
    pub fake_sharpdbg: Option<FakeArchive>,
    /// Receives install progress.
    pub emit: Arc<dyn Fn(DebugEvent) + Send + Sync>,
    pub xattr: Arc<Xattr>,
}

impl ToolchainOptions {
    /// Real settings: archives from the pinned sources through `fetcher`, install under `dir`.
    pub fn new(dir: PathBuf, emit: Arc<dyn Fn(DebugEvent) + Send + Sync>) -> Self {
        Self {
            dir,
            fetcher: Arc::new(HttpsFetcher),
            platform: this_platform().to_string(),
            arch: this_arch().to_string(),
            dotnet_runtimes: Arc::new(read_dotnet_runtimes),
            fake_installed: false,
            fake_sharpdbg: None,
            emit,
            xattr: Arc::new(system_xattr),
        }
    }
}

struct Running {
    cancel: AtomicBool,
    outcome: Mutex<Option<Result<ToolchainStatus, String>>>,
    done: Condvar,
}

/// The installable debuggers of this machine.
pub struct ToolchainService {
    options: ToolchainOptions,
    key: String,
    runtimes: OnceLock<Vec<u32>>,
    running: Mutex<HashMap<ToolchainId, Arc<Running>>>,
}

/// The major versions of installed .NET runtimes, from `dotnet --list-runtimes`.
pub fn read_dotnet_runtimes() -> Vec<u32> {
    let Ok(output) = Command::new("dotnet").arg("--list-runtimes").output() else {
        return Vec::new();
    };
    let Ok(pattern) = Regex::new(r"Microsoft\.NETCore\.App (\d+)\.") else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    pattern
        .captures_iter(&text)
        .filter_map(|found| found.get(1)?.as_str().parse().ok())
        .collect()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The spec of a tool with its artifact and entry on a platform. The SharpDbg test override replaces the archive.
type Resolved = (ToolSpec, Option<(Artifact, &'static str)>);

impl ToolchainService {
    /// A service with the given settings.
    pub fn new(options: ToolchainOptions) -> Self {
        let key = platform_key(&options.platform, &options.arch);
        Self {
            options,
            key,
            runtimes: OnceLock::new(),
            running: Mutex::new(HashMap::new()),
        }
    }

    /// Every tool's state, in the UI's order.
    pub fn all(&self) -> Vec<ToolchainStatus> {
        ToolchainId::ALL.iter().map(|id| self.status(*id)).collect()
    }

    fn fake_for(&self, id: ToolchainId) -> Option<&FakeArchive> {
        if id == ToolchainId::SharpDbg {
            self.options.fake_sharpdbg.as_ref()
        } else {
            None
        }
    }

    fn resolve(&self, id: ToolchainId) -> Resolved {
        let spec = spec_on(id, &self.key);
        if let Some(fake) = self.fake_for(id) {
            let entry = artifact_for(&spec, &self.key)
                .map(|(_, entry)| entry)
                .unwrap_or("SharpDbg.Cli.dll");
            let artifact = Artifact {
                url: url::Url::from_file_path(&fake.path)
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                sha256: fake.sha256.clone(),
                size: fake.size,
                kind: ArchiveKind::Zip,
                root: String::new(),
            };
            return (
                ToolSpec {
                    version: "0.0.0-test",
                    ..spec
                },
                Some((artifact, entry)),
            );
        }
        let found = artifact_for(&spec, &self.key);
        (spec, found)
    }

    fn dir_of(&self, spec: &ToolSpec) -> PathBuf {
        self.options.dir.join(spec.folder).join(spec.version)
    }

    /// The state of one tool, from the marker file of its install.
    pub fn status(&self, id: ToolchainId) -> ToolchainStatus {
        let (spec, found) = self.resolve(id);
        let installed = if self.options.fake_installed && self.fake_for(id).is_none() {
            true
        } else {
            found.is_some() && self.dir_of(&spec).join(MARKER).is_file()
        };
        ToolchainStatus {
            id,
            label: spec.label.to_string(),
            version: spec.version.to_string(),
            size_bytes: found
                .as_ref()
                .map(|(artifact, _)| artifact.size)
                .unwrap_or(0),
            installed,
            platform_supported: found.is_some(),
            note: spec.note.map(str::to_string),
        }
    }

    /// Downloads and installs a tool. A second call while one runs waits for that install's outcome.
    pub fn install(&self, id: ToolchainId) -> Result<ToolchainStatus, String> {
        let (state, existing) = {
            let mut active = lock(&self.running);
            match active.get(&id) {
                Some(existing) => (Arc::clone(existing), true),
                None => {
                    let fresh = Arc::new(Running {
                        cancel: AtomicBool::new(false),
                        outcome: Mutex::new(None),
                        done: Condvar::new(),
                    });
                    active.insert(id, Arc::clone(&fresh));
                    (fresh, false)
                }
            }
        };
        if existing {
            return wait_for(&state);
        }
        let outcome = self.run_install(id, &state);
        lock(&self.running).remove(&id);
        *lock(&state.outcome) = Some(outcome.clone());
        state.done.notify_all();
        outcome
    }

    fn run_install(&self, id: ToolchainId, state: &Running) -> Result<ToolchainStatus, String> {
        let (spec, found) = self.resolve(id);
        let Some((artifact, _)) = found else {
            return Err(format!(
                "{} is not available for this platform.",
                spec.label
            ));
        };
        self.send(id, ToolchainState::Downloading, 0, None);
        let progress = |percent: u8, verifying: bool| {
            self.send(
                id,
                if verifying {
                    ToolchainState::Verifying
                } else {
                    ToolchainState::Downloading
                },
                percent,
                None,
            )
        };
        let options = InstallOptions {
            fetcher: self.options.fetcher.as_ref(),
            cancel: &state.cancel,
            platform: &self.options.platform,
            xattr: self.options.xattr.as_ref(),
            progress: &progress,
        };
        match install_artifact(&artifact, &self.dir_of(&spec), &options) {
            Ok(()) => {
                self.send(id, ToolchainState::Installed, 100, None);
                Ok(self.status(id))
            }
            Err(error) => {
                let message = if state.cancel.load(Ordering::SeqCst) {
                    "Cancelled.".to_string()
                } else {
                    error.0
                };
                self.send(id, ToolchainState::Failed, 0, Some(message.clone()));
                Err(message)
            }
        }
    }

    fn send(&self, id: ToolchainId, state: ToolchainState, percent: u8, message: Option<String>) {
        (self.options.emit)(DebugEvent::Toolchain {
            id,
            state,
            percent,
            message,
        });
    }

    /// Asks a running install of a tool to stop.
    pub fn cancel(&self, id: ToolchainId) {
        if let Some(state) = lock(&self.running).get(&id) {
            state.cancel.store(true, Ordering::SeqCst);
        }
    }

    fn runtimes(&self) -> &[u32] {
        self.runtimes
            .get_or_init(|| (self.options.dotnet_runtimes)())
    }
}

fn wait_for(state: &Running) -> Result<ToolchainStatus, String> {
    let mut outcome = lock(&state.outcome);
    while outcome.is_none() {
        outcome = state
            .done
            .wait(outcome)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    outcome
        .clone()
        .unwrap_or_else(|| Err("The install stopped.".to_string()))
}

impl Toolchain for ToolchainService {
    fn status(&self, id: ToolchainId) -> ToolchainStatus {
        ToolchainService::status(self, id)
    }

    fn location(&self, id: ToolchainId) -> Option<ToolchainPlace> {
        if !ToolchainService::status(self, id).installed {
            return None;
        }
        let (spec, found) = self.resolve(id);
        let (_, entry) = found?;
        let dir = self.dir_of(&spec);
        let full = dir.join(entry).to_string_lossy().to_string();
        Some(ToolchainPlace { dir, entry: full })
    }

    fn dotnet_debugger(&self) -> ToolchainId {
        if self.options.fake_installed || self.options.fake_sharpdbg.is_some() {
            return ToolchainId::SharpDbg;
        }
        if self.runtimes().iter().any(|major| *major >= 10) {
            return ToolchainId::SharpDbg;
        }
        if artifact_for(spec_of(ToolchainId::NetCoreDbg), &self.key).is_some() {
            ToolchainId::NetCoreDbg
        } else {
            ToolchainId::SharpDbg
        }
    }
}
