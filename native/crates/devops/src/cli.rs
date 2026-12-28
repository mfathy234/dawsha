//! Runs the gh and git programs through an injected runner, with the environment Dawsha sets for them.

use crate::transport::{CliCall, CliReply, CliRunner};
use dawsha_git::{check_local, READ_ONLY_SAFE};
use std::path::Path;

/// The default limit for quick gh calls.
pub const QUICK_MS: u64 = 30_000;
/// The limit for calls that push, merge or create, which can take a while.
pub const SLOW_MS: u64 = 90_000;

/// A GitHub credential handed to gh through the environment, never through arguments.
#[derive(Clone, Copy)]
pub struct GhCredential<'a> {
    pub host: &'a str,
    pub token: &'a str,
}

impl std::fmt::Debug for GhCredential<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GhCredential")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// The program name for gh. `DAWSHA_GH_COMMAND` names another program, for tests.
pub fn gh_program(override_command: Option<&str>) -> String {
    match override_command {
        Some(command) if !command.trim().is_empty() => command.trim().to_owned(),
        _ => "gh".to_owned(),
    }
}

/// The variables that keep gh from prompting, colouring or paging.
pub fn gh_base_env() -> Vec<(String, String)> {
    [
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GH_SPINNER_DISABLED", "1"),
        ("NO_COLOR", "1"),
        ("GH_PAGER", ""),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

/// The token variable gh reads for a host: GH_TOKEN for github.com and GitHub Enterprise Cloud, else GH_ENTERPRISE_TOKEN.
pub fn gh_token_name(host: &str) -> &'static str {
    if host == "github.com" || host.ends_with(".ghe.com") {
        "GH_TOKEN"
    } else {
        "GH_ENTERPRISE_TOKEN"
    }
}

/// The gh and git programs, run through one runner.
pub struct Tools<'a> {
    runner: &'a dyn CliRunner,
    gh_program: String,
}

impl<'a> Tools<'a> {
    /// Wraps a runner. `gh_override` is the `DAWSHA_GH_COMMAND` value, if any.
    pub fn new(runner: &'a dyn CliRunner, gh_override: Option<&str>) -> Self {
        Self {
            runner,
            gh_program: gh_program(gh_override),
        }
    }

    /// Runs gh with an argument array. Every value must already be validated by the caller.
    pub fn gh(&self, cwd: &str, args: &[&str], timeout_ms: u64) -> CliReply {
        self.gh_with(cwd, args, timeout_ms, None, None)
    }

    /// Runs gh with an optional credential in the environment and optional stdin.
    pub fn gh_with(
        &self,
        cwd: &str,
        args: &[&str],
        timeout_ms: u64,
        credential: Option<GhCredential<'_>>,
        stdin: Option<&str>,
    ) -> CliReply {
        let mut env = gh_base_env();
        if let Some(credential) = credential {
            env.push((
                gh_token_name(credential.host).to_owned(),
                credential.token.to_owned(),
            ));
        }
        let owned = to_owned_args(args);
        self.runner.run(&CliCall {
            cwd,
            program: &self.gh_program,
            args: &owned,
            env: &env,
            stdin,
            timeout_ms,
        })
    }

    /// Runs git with an argument array in the given folder, unless its Git data points at another computer.
    pub fn git(&self, cwd: &str, args: &[&str], timeout_ms: u64) -> CliReply {
        if let Err(message) = check_local(Path::new(cwd)) {
            return CliReply {
                message,
                ..CliReply::default()
            };
        }
        let owned = to_owned_args(&[&READ_ONLY_SAFE[..], args].concat());
        self.runner.run(&CliCall {
            cwd,
            program: "git",
            args: &owned,
            env: &[],
            stdin: None,
            timeout_ms,
        })
    }
}

fn to_owned_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}
