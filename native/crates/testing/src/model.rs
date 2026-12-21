//! The shapes a test run and its results are described with, shared by discovery, runs and the window.

/// A test runner Dawsha knows how to drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TestFramework {
    Dotnet,
    Vitest,
    Jest,
    Pytest,
}

impl TestFramework {
    /// The lower-case name used in ids and messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dotnet => "dotnet",
            Self::Vitest => "vitest",
            Self::Jest => "jest",
            Self::Pytest => "pytest",
        }
    }
}

/// How one test ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestOutcome {
    Pass,
    Fail,
    Skip,
}

/// One test the tree knows about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestCase {
    /// Stable key: the fully qualified name (dotnet), `file::suite > name` (JS) or the pytest node id.
    pub id: String,
    pub framework: TestFramework,
    pub name: String,
    /// The class, suite or module the test sits in.
    pub group: String,
    /// Project-relative path with `/`, when known.
    pub file: Option<String>,
    pub line: Option<u32>,
    /// The project (csproj folder) a dotnet test belongs to.
    pub project: Option<String>,
}

impl TestCase {
    /// A test with only its id, framework, name and group; file, line and project unset.
    pub fn new(id: &str, framework: TestFramework, name: &str, group: &str) -> Self {
        Self {
            id: id.to_owned(),
            framework,
            name: name.to_owned(),
            group: group.to_owned(),
            file: None,
            line: None,
            project: None,
        }
    }
}

/// The outcome of one test in a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestResult {
    pub id: String,
    pub outcome: TestOutcome,
    pub ms: u64,
    pub message: Option<String>,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub stack: Option<String>,
    /// Where the failure happened, when the stack names a project file.
    pub file: Option<String>,
    pub line: Option<u32>,
}

impl TestResult {
    /// A result with only its id, outcome and duration.
    pub fn new(id: &str, outcome: TestOutcome, ms: u64) -> Self {
        Self {
            id: id.to_owned(),
            outcome,
            ms,
            message: None,
            expected: None,
            actual: None,
            stack: None,
            file: None,
            line: None,
        }
    }
}

/// One line of coverage: how many times it ran, and whether only some of its branches did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestCoverageLine {
    pub line: u32,
    pub hits: u64,
    pub partial: bool,
}

/// Which tests a run covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestScope {
    All,
    Ids(Vec<String>),
}

/// A request to run tests in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestRunRequest {
    pub folder: String,
    pub run_id: String,
    pub scope: TestScope,
    pub coverage: bool,
    /// The tests the caller resolved the scope to; their framework, file and name build the command.
    pub tests: Vec<TestCase>,
    /// Files whose every test is in `tests`, so a runner can take the file without a name filter.
    pub whole_files: Vec<String>,
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunDone {
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub coverage: bool,
}

/// One thing a run reports: a batch of results, tests it found, a note, or the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestEvent {
    pub run_id: String,
    pub results: Option<Vec<TestResult>>,
    /// Tests the run found that the tree did not know yet.
    pub found: Option<Vec<TestCase>>,
    pub note: Option<String>,
    pub done: Option<RunDone>,
}

/// What discovery found in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub tests: Vec<TestCase>,
    pub frameworks: Vec<TestFramework>,
    pub truncated: bool,
}

/// The coverage lines of one file, and when the coverage was last merged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageRead {
    pub lines: Vec<TestCoverageLine>,
    pub updated_at: i64,
}
