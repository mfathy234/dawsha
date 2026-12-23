//! The debug contract shared by the run bar, the Run & Debug view and the services (shared/debug.ts).
//! Paths are repo-relative with forward slashes unless a field says otherwise.

/// Sizes and counts the debug UI relies on.
pub const FRAMES_PER_PAGE: usize = 20;
/// Variables returned per page.
pub const VARIABLES_PER_PAGE: usize = 100;
/// Longest value the UI may receive, in bytes.
pub const VALUE_BYTES: usize = 4096;
/// How long output is held before it is sent to the UI.
pub const OUTPUT_BATCH_MS: u64 = 50;
/// Output kept per app for the tail view, in bytes.
pub const OUTPUT_KEEP_BYTES: usize = 400_000;
/// Most apps running at once.
pub const MAX_RUNNING: usize = 8;

/// Run, debug or Hot Reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Run,
    Debug,
    Hot,
}

/// The kind of a run configuration, which decides how it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigKind {
    Net,
    Node,
    Python,
    Docker,
    Cargo,
    Custom,
}

/// A run configuration as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunConfig {
    /// Stable across scans: `<source>#<name>`.
    pub id: String,
    pub name: String,
    /// The app it starts, shown while it runs.
    pub app: String,
    /// Group heading in the dropdown.
    pub group: String,
    /// Short form shown on the right of the dropdown button.
    pub group_short: String,
    pub kind: ConfigKind,
    /// File the configuration came from.
    pub source: String,
    /// Working folder.
    pub cwd: String,
    /// The address it listens on, when known.
    pub url: Option<String>,
    pub can_debug: bool,
    pub can_hot: bool,
    /// Saved in `.dawsha/run.json` (or an override of a detected one).
    pub custom: bool,
    /// The file and line that start it.
    pub entry: Option<EntryPoint>,
    pub command: String,
    pub args: String,
    pub env: Vec<(String, String)>,
}

/// The file and 1-based line that start a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryPoint {
    pub path: String,
    pub line: usize,
}

/// The configurations of a checkout and the last one chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunConfigList {
    pub configs: Vec<RunConfig>,
    pub warnings: Vec<String>,
    pub selected: Option<String>,
}

/// What the user typed to save a configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustomConfigInput {
    /// Set when editing; a detected id saves an override.
    pub id: Option<String>,
    pub name: String,
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub url: Option<String>,
}

/// Where an app is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppStatus {
    Building,
    Starting,
    Running,
    Stopping,
    Exited,
    Failed,
}

/// One app the run service started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunApp {
    pub id: String,
    pub config_id: String,
    pub folder: String,
    pub name: String,
    pub kind: ConfigKind,
    pub mode: RunMode,
    pub status: AppStatus,
    pub url: Option<String>,
    pub started_at: i64,
    pub pid: Option<u32>,
    pub session_id: Option<String>,
    pub exit_code: Option<i32>,
    /// A debug session has unapplied source edits.
    pub restart_needed: bool,
}

/// A compiler or MSBuild problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildProblem {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    pub code: String,
    pub message: String,
}

/// Error or warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A debugger toolchain Dawsha can install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolchainId {
    SharpDbg,
    NetCoreDbg,
    JsDebug,
    DebugPy,
}

impl ToolchainId {
    /// The name used in messages and in the manifest.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolchainId::SharpDbg => "sharpdbg",
            ToolchainId::NetCoreDbg => "netcoredbg",
            ToolchainId::JsDebug => "js-debug",
            ToolchainId::DebugPy => "debugpy",
        }
    }

    /// Every toolchain, in the order the UI lists them.
    pub const ALL: [ToolchainId; 4] = [
        ToolchainId::SharpDbg,
        ToolchainId::NetCoreDbg,
        ToolchainId::JsDebug,
        ToolchainId::DebugPy,
    ];
}

/// The state of one installable toolchain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainStatus {
    pub id: ToolchainId,
    pub label: String,
    pub version: String,
    pub size_bytes: u64,
    pub installed: bool,
    pub platform_supported: bool,
    pub note: Option<String>,
}

/// The owner of a port that is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortOwner {
    pub pid: u32,
    pub name: String,
    pub started_at: Option<String>,
}

/// What a start returned to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Ok(RunApp),
    PortInUse {
        config_id: String,
        port: u16,
        owner: Option<PortOwner>,
    },
    BuildFailed {
        app_id: String,
        problems: Vec<BuildProblem>,
    },
    DebuggerMissing {
        toolchain: ToolchainStatus,
    },
    NeedsTrust(TrustPrompt),
    Error(String),
}

/// What the user must approve before a committed configuration runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustPrompt {
    pub config_id: String,
    pub name: String,
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub reason: TrustReason,
    pub hash: String,
}

/// Why approval is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustReason {
    New,
    Changed,
}

/// A single test to debug, from the test runner's own script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugTestTarget {
    pub framework: TestFramework,
    /// Project-relative path of the test file.
    pub file: String,
    /// The test's own name, used as the runner's name filter.
    pub name: String,
}

/// JavaScript test runners that can be debugged one test at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestFramework {
    Vitest,
    Jest,
}

/// Options for a start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunOptions {
    /// Debug one test instead of a run configuration.
    pub test: Option<DebugTestTarget>,
    /// Start on this port instead of the configured one.
    pub port: Option<u16>,
}

/// A breakpoint in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBreakpoint {
    pub line: usize,
    pub enabled: bool,
    pub condition: Option<String>,
    pub hit_condition: Option<String>,
    pub log_message: Option<String>,
}

/// An exception filter the user can turn on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionFilter {
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

/// The filters every project starts with: uncaught on, all off.
pub fn default_exception_filters() -> Vec<ExceptionFilter> {
    vec![
        ExceptionFilter {
            id: "all".to_string(),
            label: "All exceptions".to_string(),
            enabled: false,
        },
        ExceptionFilter {
            id: "uncaught".to_string(),
            label: "Uncaught exceptions".to_string(),
            enabled: true,
        },
    ]
}

/// Breakpoints and exception choices of one checkout.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedBreakpoints {
    pub files: Vec<(String, Vec<SourceBreakpoint>)>,
    pub exceptions: Vec<ExceptionFilter>,
}

/// One stack frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFrameInfo {
    pub id: i64,
    pub name: String,
    /// Repo-relative when inside the checkout, else absolute; None when the adapter has no source.
    pub file: Option<String>,
    pub line: i64,
    pub column: i64,
    pub external: bool,
}

/// A scope of a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeInfo {
    pub name: String,
    pub reference: i64,
    pub expensive: bool,
}

/// One variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableInfo {
    pub name: String,
    pub value: String,
    pub type_name: Option<String>,
    /// Non-zero when it can be expanded.
    pub reference: i64,
    /// The value was cut at 4 KB.
    pub truncated: bool,
}

/// A page of variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariablePage {
    pub items: Vec<VariableInfo>,
    pub has_more: bool,
}

/// A page of stack frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackPage {
    pub frames: Vec<StackFrameInfo>,
    pub total: i64,
}

/// The answer to an evaluate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalResult {
    pub value: String,
    pub type_name: Option<String>,
    pub reference: i64,
    pub truncated: bool,
    pub error: Option<String>,
}

/// Session state the UI shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Starting,
    Running,
    Paused,
    Ended,
}

/// A debug session as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSnapshot {
    pub id: String,
    pub app_id: String,
    pub folder: String,
    pub name: String,
    pub state: SessionState,
    pub thread_id: Option<i64>,
    /// breakpoint, step, exception, pause, entry
    pub reason: Option<String>,
    pub top: Option<StackFrameInfo>,
    /// The exception text when it stopped on one.
    pub description: Option<String>,
}

/// What the user can do to a running session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugControl {
    Continue,
    Pause,
    StepOver,
    StepInto,
    StepOut,
    Restart,
    Stop,
}

/// Where output came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputCategory {
    Stdout,
    Stderr,
    Console,
    Important,
}

/// A Hot Reload status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotReloadEvent {
    pub app_id: String,
    pub outcome: HotOutcome,
    pub message: String,
    pub file: Option<String>,
    pub ms: Option<u64>,
}

/// What a Hot Reload line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotOutcome {
    Applied,
    CannotApply,
    Building,
}

/// A toolchain install state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolchainState {
    Downloading,
    Verifying,
    Installed,
    Failed,
}

/// Everything the debug services push to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugEvent {
    Apps(Vec<RunApp>),
    Output {
        app_id: String,
        text: String,
        category: OutputCategory,
        seq: u64,
    },
    Session(SessionSnapshot),
    Breakpoints {
        folder: String,
        file: String,
        items: Vec<BreakpointMark>,
    },
    Hot(HotReloadEvent),
    Build {
        app_id: String,
        problems: Vec<BuildProblem>,
    },
    Toolchain {
        id: ToolchainId,
        state: ToolchainState,
        percent: u8,
        message: Option<String>,
    },
}

/// Where the adapter put one breakpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointMark {
    pub line: usize,
    pub verified: bool,
    pub message: Option<String>,
}
