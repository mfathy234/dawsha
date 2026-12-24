//! The regular expressions the services crate compiles once. A pattern that does not compile is `None`, and every caller treats `None` as no match, so no library path panics; the tests check that each one compiles.

use std::sync::LazyLock;

use regex::Regex;

/// A compiled pattern, or `None` when the source is not a valid expression.
pub type Pattern = LazyLock<Option<Regex>>;

/// SGR terminal colour codes.
pub const ANSI_SGR: &str = r"\x1b\[[0-9;]*m";
/// Any terminal escape: CSI sequences and OSC sequences up to BEL or ST.
pub const TERMINAL_ESCAPE: &str = r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*(?:\x07|\x1b\\)";
/// A CSI sequence that ends in a letter, as `docker stats` colours its rows.
pub const CSI_LETTER: &str = r"\x1b\[[0-9;]*[A-Za-z]";
/// A word that marks a log line as an error.
pub const ERROR_WORD: &str = r"(?i)\b(?:error|failed|fatal|exception|fail)\b";
/// A word that marks a log line as a warning.
pub const WARN_WORD: &str = r"(?i)\bwarn(?:ing)?\b";
/// `[[dd-]hh:]mm:ss[.fraction]`, the elapsed and CPU time columns of `ps`.
pub const ELAPSED_TIME: &str = r"^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+(?:\.\d+)?)$";
/// One `ps -axo pid=,ppid=,etime=,rss=,comm=` row.
pub const PS_ELAPSED_ROW: &str = r"^\s*(\d+)\s+(\d+)\s+(\S+)\s+(\d+)\s+(.+?)\s*$";
/// One `ps -axo pid=,ppid=,lstart=,rss=,time=,command=` row, with the start date in its five fields.
pub const PS_TABLE_ROW: &str = r"^\s*(\d+)\s+(\d+)\s+(\w{3}\s+\w{3}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2}\s+\d{4})\s+(\d+)\s+(\S+)\s+(.*)$";
/// One `pid workingSetKB cpuMs` line of the live sampler.
pub const LIVE_LINE: &str = r"^(\d+) (\d+) (\d+)$";
/// A full or short container id.
pub const CONTAINER_ID: &str = r"^(?:[a-f0-9]{12}|[a-f0-9]{64})$";
/// A container id as the live sampler checks it: 12 to 64 hex digits.
pub const CONTAINER_ID_LOOSE: &str = r"^[a-f0-9]{12,64}$";
/// The memory column of `docker stats`, such as `12.5MiB / 2GiB`.
pub const DOCKER_USAGE: &str = r"^([\d.]+)\s*([A-Za-z]+)";
/// The CPU column of `docker stats`, such as `1.25%`.
pub const DOCKER_PERCENT: &str = r"^([\d.]+)%$";
/// One assignment line of a dotenv file.
pub const DOTENV_LINE: &str = r#"(?m)^\s*(?:export\s+)?([\w.-]+)(?:\s*=\s*?|:\s+?)(?:\s*'(?:\\'|[^'])*'|\s*"(?:\\"|[^"])*"|\s*`(?:\\`|[^`])*`|[^#\r\n]+)?\s*(?:#.*)?$"#;
/// A dotenv file name: `.env` or `.env.something`.
pub const ENV_FILE_NAME: &str = r"^\.env(?:\..+)?$";
/// A log file name the log picker offers.
pub const LOG_FILE_NAME: &str = r"(?i)(?:\.log$|^log.*\.txt$|^errorlog$)";
/// The phrase a program uses when a port is taken.
pub const PORT_TAKEN_PHRASE: &str =
    r"(?i)port\s+(\d{2,5})\s+is\s+(?:already\s+)?(?:in use|taken|busy)";
/// A line that reports an address already in use.
pub const ADDRESS_IN_USE_LINE: &str =
    r"(?i)EADDRINUSE|address already in use|(?:listen|bind)\b.*\balready";
/// The port named on an address-in-use line.
pub const ADDRESS_IN_USE_PORT: &str =
    r"(?i)(?:EADDRINUSE|address already in use|\bin use)\b[^\n]*?:(\d{2,5})(?:\D|$)";
/// A clock time such as `10:42:17.123`, which is never a port.
pub const CLOCK_TIME: &str = r"\b\d{1,2}:\d{2}:\d{2}(?:[.,]\d+)?\b";
/// The dev server programs the port list names.
pub const DEV_TOOL_NAME: &str = r#"(?i)(?:^|[\\/\s"])(vite|next|nuxt|webpack-dev-server|webpack|astro|remix|svelte-kit|storybook|nodemon|ts-node|tsx|http-server|serve|live-server|parcel|ng|expo|uvicorn|gunicorn|flask|rails|puma|jekyll|hugo)(?:\.[cm]?js)?(?:["\s]|$)"#;

/// Terminal colour codes.
pub static ANSI_SGR_RE: Pattern = LazyLock::new(|| Regex::new(ANSI_SGR).ok());
/// Terminal escapes of any kind.
pub static TERMINAL_ESCAPE_RE: Pattern = LazyLock::new(|| Regex::new(TERMINAL_ESCAPE).ok());
/// CSI sequences ending in a letter.
pub static CSI_LETTER_RE: Pattern = LazyLock::new(|| Regex::new(CSI_LETTER).ok());
/// Error words in log lines.
pub static ERROR_WORD_RE: Pattern = LazyLock::new(|| Regex::new(ERROR_WORD).ok());
/// Warning words in log lines.
pub static WARN_WORD_RE: Pattern = LazyLock::new(|| Regex::new(WARN_WORD).ok());
/// Elapsed and CPU time columns.
pub static ELAPSED_TIME_RE: Pattern = LazyLock::new(|| Regex::new(ELAPSED_TIME).ok());
/// `ps` rows read with elapsed time.
pub static PS_ELAPSED_ROW_RE: Pattern = LazyLock::new(|| Regex::new(PS_ELAPSED_ROW).ok());
/// `ps` rows read with a start date.
pub static PS_TABLE_ROW_RE: Pattern = LazyLock::new(|| Regex::new(PS_TABLE_ROW).ok());
/// Live sampler lines.
pub static LIVE_LINE_RE: Pattern = LazyLock::new(|| Regex::new(LIVE_LINE).ok());
/// Full or short container ids.
pub static CONTAINER_ID_RE: Pattern = LazyLock::new(|| Regex::new(CONTAINER_ID).ok());
/// Container ids of 12 to 64 hex digits.
pub static CONTAINER_ID_LOOSE_RE: Pattern = LazyLock::new(|| Regex::new(CONTAINER_ID_LOOSE).ok());
/// Memory column of `docker stats`.
pub static DOCKER_USAGE_RE: Pattern = LazyLock::new(|| Regex::new(DOCKER_USAGE).ok());
/// CPU column of `docker stats`.
pub static DOCKER_PERCENT_RE: Pattern = LazyLock::new(|| Regex::new(DOCKER_PERCENT).ok());
/// Dotenv assignments.
pub static DOTENV_LINE_RE: Pattern = LazyLock::new(|| Regex::new(DOTENV_LINE).ok());
/// Dotenv file names.
pub static ENV_FILE_NAME_RE: Pattern = LazyLock::new(|| Regex::new(ENV_FILE_NAME).ok());
/// Log file names.
pub static LOG_FILE_NAME_RE: Pattern = LazyLock::new(|| Regex::new(LOG_FILE_NAME).ok());
/// "Port N is already in use" phrasing.
pub static PORT_TAKEN_PHRASE_RE: Pattern = LazyLock::new(|| Regex::new(PORT_TAKEN_PHRASE).ok());
/// Address-in-use lines.
pub static ADDRESS_IN_USE_LINE_RE: Pattern = LazyLock::new(|| Regex::new(ADDRESS_IN_USE_LINE).ok());
/// The port on an address-in-use line.
pub static ADDRESS_IN_USE_PORT_RE: Pattern = LazyLock::new(|| Regex::new(ADDRESS_IN_USE_PORT).ok());
/// Clock times.
pub static CLOCK_TIME_RE: Pattern = LazyLock::new(|| Regex::new(CLOCK_TIME).ok());
/// Dev server tool names in a command line.
pub static DEV_TOOL_NAME_RE: Pattern = LazyLock::new(|| Regex::new(DEV_TOOL_NAME).ok());

/// True when the pattern compiled and matches `text`.
pub fn matches(pattern: &Pattern, text: &str) -> bool {
    pattern.as_ref().is_some_and(|re| re.is_match(text))
}

/// `text` with every match of the pattern removed; unchanged when the pattern did not compile.
pub fn strip(pattern: &Pattern, text: &str) -> String {
    match pattern.as_ref() {
        Some(re) => re.replace_all(text, "").into_owned(),
        None => text.to_string(),
    }
}

/// Output that might be an address-in-use message, checked before the port is read.
pub const PORT_HINT: &str = r"(?i)in\s*use|already|EADDRINUSE|taken|busy";
/// Output that might be an address-in-use message, checked before the port is read.
pub static PORT_HINT_RE: Pattern = LazyLock::new(|| Regex::new(PORT_HINT).ok());

/// The version digits of an installed or latest version.
pub const SEMVER: &str = r"(\d+)(?:\.(\d+))?(?:\.(\d+))?";
/// A valid npm, pnpm or yarn package name, with an optional scope.
pub const NPM_PACKAGE_NAME: &str = r"(?i)^(@[a-z0-9~][a-z0-9._~-]*/)?[a-z0-9~][a-z0-9._~-]*$";
/// A valid NuGet or pip package name.
pub const PLAIN_PACKAGE_NAME: &str = r"^[A-Za-z0-9][A-Za-z0-9._-]*$";
/// A version string a package manager accepts.
pub const PACKAGE_VERSION: &str = r"^[0-9A-Za-z][0-9A-Za-z.+_~-]*$";
/// The package name at the start of a requirements line.
pub const REQUIREMENT_NAME: &str = r"^([A-Za-z0-9][A-Za-z0-9._-]*)";
/// A trailing comment on a requirements line.
pub const REQUIREMENT_COMMENT: &str = r"\s+#.*$";
/// One row of `dotnet list package --outdated`.
pub const DOTNET_OUTDATED_ROW: &str = r"^\s*>\s+(\S+)\s+(.*)$";
/// A manifest file the dependency check finds.
pub const DEPS_MANIFEST: &str =
    r"(?i)^(package\.json|requirements\.txt|pyproject\.toml|.+\.(cs|fs|vb)proj)$";
/// A lock file that picks the package manager of a project.
pub const DEPS_LOCKFILE: &str = r"(^|/)(pnpm-lock\.yaml|yarn\.lock)$";
/// A requirements file at any depth.
pub const DEPS_REQUIREMENTS_FILE: &str = r"(^|/)requirements\.txt$";
/// The word error in a dotnet message.
pub const ERROR_WORD_IGNORE_CASE: &str = r"(?i)\berror\b";

/// `Pattern` for [`SEMVER`].
pub static SEMVER_RE: Pattern = LazyLock::new(|| Regex::new(SEMVER).ok());
/// `Pattern` for [`NPM_PACKAGE_NAME`].
pub static NPM_PACKAGE_NAME_RE: Pattern = LazyLock::new(|| Regex::new(NPM_PACKAGE_NAME).ok());
/// `Pattern` for [`PLAIN_PACKAGE_NAME`].
pub static PLAIN_PACKAGE_NAME_RE: Pattern = LazyLock::new(|| Regex::new(PLAIN_PACKAGE_NAME).ok());
/// `Pattern` for [`PACKAGE_VERSION`].
pub static PACKAGE_VERSION_RE: Pattern = LazyLock::new(|| Regex::new(PACKAGE_VERSION).ok());
/// `Pattern` for [`REQUIREMENT_NAME`].
pub static REQUIREMENT_NAME_RE: Pattern = LazyLock::new(|| Regex::new(REQUIREMENT_NAME).ok());
/// `Pattern` for [`REQUIREMENT_COMMENT`].
pub static REQUIREMENT_COMMENT_RE: Pattern = LazyLock::new(|| Regex::new(REQUIREMENT_COMMENT).ok());
/// `Pattern` for [`DOTNET_OUTDATED_ROW`].
pub static DOTNET_OUTDATED_ROW_RE: Pattern = LazyLock::new(|| Regex::new(DOTNET_OUTDATED_ROW).ok());
/// `Pattern` for [`DEPS_MANIFEST`].
pub static DEPS_MANIFEST_RE: Pattern = LazyLock::new(|| Regex::new(DEPS_MANIFEST).ok());
/// `Pattern` for [`DEPS_LOCKFILE`].
pub static DEPS_LOCKFILE_RE: Pattern = LazyLock::new(|| Regex::new(DEPS_LOCKFILE).ok());
/// `Pattern` for [`DEPS_REQUIREMENTS_FILE`].
pub static DEPS_REQUIREMENTS_FILE_RE: Pattern =
    LazyLock::new(|| Regex::new(DEPS_REQUIREMENTS_FILE).ok());
/// `Pattern` for [`ERROR_WORD_IGNORE_CASE`].
pub static ERROR_WORD_IGNORE_CASE_RE: Pattern =
    LazyLock::new(|| Regex::new(ERROR_WORD_IGNORE_CASE).ok());
