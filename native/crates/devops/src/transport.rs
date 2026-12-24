//! Injectable transport contracts for HTTP and command execution.

use std::collections::BTreeMap;

/// An HTTP request passed to an injected sender.
#[derive(Clone, Debug, Default)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
}

/// An HTTP response returned by an injected sender.
#[derive(Clone, Debug, Default)]
pub struct HttpReply {
    pub status: u16,
    pub body: String,
}

/// Sends HTTP requests. Implementations can be fakes in tests.
pub trait HttpSend {
    fn send(&self, request: HttpRequest) -> Result<HttpReply, String>;
}

/// A CLI execution result with no credential material.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CliReply {
    pub ok: bool,
    pub missing: bool,
    pub stdout: String,
    pub message: String,
}

/// One program run: an argument vector (never a shell string), its environment additions, and optional stdin.
#[derive(Clone, Debug)]
pub struct CliCall<'a> {
    pub cwd: &'a str,
    pub program: &'a str,
    pub args: &'a [String],
    pub env: &'a [(String, String)],
    pub stdin: Option<&'a str>,
    pub timeout_ms: u64,
}

/// Runs a program using an argument vector rather than a shell command string.
pub trait CliRunner {
    fn run(&self, call: &CliCall<'_>) -> CliReply;
}
