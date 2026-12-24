//! The shapes the profiler reports: tools, processes, traces, heap snapshots and counter reads.

use crate::counters::CounterSample;
use crate::speedscope::FlameData;

/// The dotnet diagnostics tools the profiler drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilerToolName {
    DotnetTrace,
    DotnetCounters,
    DotnetGcdump,
}

/// Every tool, in the order the status reports them.
pub const PROFILER_TOOLS: [ProfilerToolName; 3] = [
    ProfilerToolName::DotnetTrace,
    ProfilerToolName::DotnetCounters,
    ProfilerToolName::DotnetGcdump,
];

impl ProfilerToolName {
    /// The name of the tool as the dotnet CLI knows it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DotnetTrace => "dotnet-trace",
            Self::DotnetCounters => "dotnet-counters",
            Self::DotnetGcdump => "dotnet-gcdump",
        }
    }

    /// The tool a name refers to, or `None` for anything else.
    pub fn from_name(name: &str) -> Option<Self> {
        PROFILER_TOOLS
            .into_iter()
            .find(|tool| tool.as_str() == name)
    }
}

/// Whether the dotnet CLI is there and each tool answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilerStatus {
    pub dotnet: bool,
    /// One entry per tool, in [`PROFILER_TOOLS`] order.
    pub tools: Vec<(ProfilerToolName, bool)>,
    pub recording: Option<RecordingInfo>,
}

/// A recording that is running now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingInfo {
    pub pid: u32,
    pub started_at: i64,
    pub name: String,
}

/// A running .NET process the profiler can attach to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilerProcess {
    pub pid: u32,
    pub name: String,
    pub command: String,
    /// The run bar entry that started it, when there is one.
    pub run: Option<String>,
    pub port: Option<u16>,
}

/// A saved trace, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceInfo {
    pub id: String,
    pub label: String,
    pub at: i64,
    pub bytes: u64,
    pub duration_ms: Option<f64>,
    pub samples: Option<u64>,
}

/// A trace opened for viewing: its info and its call tree.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenTrace {
    pub trace: TraceInfo,
    pub flame: FlameData,
}

/// A heap snapshot, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct HeapInfo {
    pub id: String,
    pub label: String,
    pub at: i64,
    pub pid: u32,
    /// Heap size in MB from the report.
    pub megabytes: f64,
}

/// The counter samples after a sequence number, and whether counting is still going.
#[derive(Clone, Debug, PartialEq)]
pub struct CounterRead {
    pub running: bool,
    pub samples: Vec<CounterSample>,
    pub error: Option<String>,
}

/// A source location a profiled method resolves to, relative to its project folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSpot {
    pub path: String,
    pub line: u32,
}
