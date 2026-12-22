//! The words after `dawsha agent`. Every argument is checked here, before anything is sent to a pane.

use std::collections::{BTreeMap, BTreeSet};

/// The largest prompt, in UTF-8 bytes.
pub const PROMPT_MAX_BYTES: usize = 16 * 1024;
const NAME_MAX: usize = 60;
const CWD_MAX: usize = 1024;
const LINES_DEFAULT: u64 = 40;
const LINES_MAX: u64 = 500;
const TIMEOUT_MAX_MS: u64 = 60 * 60 * 1000;

/// A refusal with the code scripts read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub message: String,
}

/// The state `dawsha agent wait` waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    Idle,
    Blocked,
    Done,
}

/// One checked command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    List,
    Start {
        agent: String,
        cwd: Option<String>,
        name: Option<String>,
        prompt: Option<String>,
        focus: bool,
    },
    Prompt {
        id: String,
        text: String,
        wait: bool,
        timeout_ms: Option<u64>,
    },
    Wait {
        id: String,
        until: Until,
        timeout_ms: Option<u64>,
    },
    Read {
        id: String,
        lines: usize,
    },
    Close {
        id: String,
    },
    Skill,
}

impl Action {
    /// The command's word.
    pub fn name(&self) -> &'static str {
        match self {
            Action::List => "list",
            Action::Start { .. } => "start",
            Action::Prompt { .. } => "prompt",
            Action::Wait { .. } => "wait",
            Action::Read { .. } => "read",
            Action::Close { .. } => "close",
            Action::Skill => "skill",
        }
    }
}

#[derive(Default)]
struct Flags {
    positional: Vec<String>,
    values: BTreeMap<String, String>,
    switches: BTreeSet<String>,
}

fn bad<T>(message: impl Into<String>) -> Result<T, Refused> {
    Err(Refused {
        code: "bad_args",
        message: message.into(),
    })
}

fn short(text: &str) -> String {
    text.chars().take(40).collect()
}

fn read_flags(args: &[String]) -> Result<Flags, Refused> {
    let mut flags = Flags::default();
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        if arg == "--" {
            flags.positional.extend(words.by_ref().cloned());
            break;
        }
        if !arg.starts_with("--") {
            flags.positional.push(arg.clone());
            continue;
        }
        let (key, inline) = match arg.split_once('=') {
            Some((key, value)) => (key, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        match key {
            "--no-focus" | "--wait" if inline.is_none() => {
                flags.switches.insert(key.to_string());
            }
            "--cwd" | "--name" | "--prompt" | "--timeout" | "--until" | "--lines" => {
                let Some(value) = inline.or_else(|| words.next().cloned()) else {
                    return bad(format!("{key} needs a value."));
                };
                if flags.values.insert(key.to_string(), value).is_some() {
                    return bad(format!("{key} was given twice."));
                }
            }
            _ => return bad(format!("Unknown option '{arg}'.")),
        }
    }
    Ok(flags)
}

fn number(flags: &Flags, key: &str, min: u64, max: u64) -> Result<Option<u64>, Refused> {
    let Some(raw) = flags.values.get(key) else {
        return Ok(None);
    };
    let digits = !raw.is_empty() && raw.len() <= 9 && raw.bytes().all(|b| b.is_ascii_digit());
    let Some(value) = raw.parse::<u64>().ok().filter(|_| digits) else {
        return bad(format!("{key} must be a whole number."));
    };
    if value < min || value > max {
        return bad(format!("{key} must be between {min} and {max}."));
    }
    Ok(Some(value))
}

fn allow_only(
    flags: &Flags,
    values: &[&str],
    switches: &[&str],
    command: &str,
) -> Result<(), Refused> {
    let stray = flags
        .values
        .keys()
        .find(|key| !values.contains(&key.as_str()))
        .or_else(|| {
            flags
                .switches
                .iter()
                .find(|key| !switches.contains(&key.as_str()))
        });
    match stray {
        Some(key) => bad(format!("{command} does not take {key}.")),
        None => Ok(()),
    }
}

fn session_id(flags: &Flags, command: &str) -> Result<String, Refused> {
    let Some(id) = flags.positional.first() else {
        return bad(format!(
            "{command} needs a session id. Run dawsha agent list."
        ));
    };
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        return bad(format!("'{}' is not a session id.", short(id)));
    }
    Ok(id.clone())
}

fn no_more(flags: &Flags, taken: usize) -> Result<(), Refused> {
    match flags.positional.get(taken) {
        Some(extra) => bad(format!("Unexpected argument '{}'.", short(extra))),
        None => Ok(()),
    }
}

fn parse_start(flags: &Flags) -> Result<Action, Refused> {
    let Some(agent) = flags.positional.first() else {
        return bad("start needs an agent: claude or codex.");
    };
    if !["claude", "codex", "agy"].contains(&agent.as_str()) {
        return bad(format!(
            "Unknown agent '{}'. Use claude or codex.",
            short(agent)
        ));
    }
    no_more(flags, 1)?;
    allow_only(
        flags,
        &["--cwd", "--name", "--prompt"],
        &["--no-focus"],
        "start",
    )?;
    let cwd = flags.values.get("--cwd").cloned();
    let name = flags.values.get("--name").cloned();
    let prompt = flags.values.get("--prompt").cloned();
    if cwd.as_ref().is_some_and(|c| {
        c.trim().is_empty() || c.encode_utf16().count() > CWD_MAX || c.contains('\0')
    }) {
        return bad(format!(
            "--cwd must be a folder path of at most {CWD_MAX} characters."
        ));
    }
    if name.as_ref().is_some_and(|n| {
        n.trim().is_empty()
            || n.encode_utf16().count() > NAME_MAX
            || n.chars().any(|c| c < ' ' || c == '\u{7f}')
    }) {
        return bad(format!(
            "--name must be 1 to {NAME_MAX} characters without control characters."
        ));
    }
    if prompt
        .as_ref()
        .is_some_and(|p| p.trim().is_empty() || p.len() > PROMPT_MAX_BYTES)
    {
        return bad(format!(
            "--prompt must be 1 byte to {} KB.",
            PROMPT_MAX_BYTES / 1024
        ));
    }
    Ok(Action::Start {
        agent: agent.clone(),
        cwd,
        name,
        prompt,
        focus: !flags.switches.contains("--no-focus"),
    })
}

fn parse_prompt(flags: &Flags) -> Result<Action, Refused> {
    let id = session_id(flags, "prompt")?;
    allow_only(flags, &["--timeout"], &["--wait"], "prompt")?;
    let Some(text) = flags.positional.get(1).filter(|t| !t.trim().is_empty()) else {
        return bad("prompt needs the text to send, in quotes.");
    };
    if flags.positional.len() > 2 {
        return bad("Put the prompt text in one pair of quotes.");
    }
    if text.len() > PROMPT_MAX_BYTES {
        return bad(format!(
            "The prompt is larger than {} KB.",
            PROMPT_MAX_BYTES / 1024
        ));
    }
    Ok(Action::Prompt {
        id,
        text: text.clone(),
        wait: flags.switches.contains("--wait"),
        timeout_ms: number(flags, "--timeout", 1000, TIMEOUT_MAX_MS)?,
    })
}

fn parse_wait(flags: &Flags) -> Result<Action, Refused> {
    let id = session_id(flags, "wait")?;
    allow_only(flags, &["--until", "--timeout"], &[], "wait")?;
    no_more(flags, 1)?;
    let until = match flags.values.get("--until").map(String::as_str) {
        Some("idle") => Until::Idle,
        Some("blocked") => Until::Blocked,
        Some("done") => Until::Done,
        _ => return bad("wait needs --until idle, blocked or done."),
    };
    Ok(Action::Wait {
        id,
        until,
        timeout_ms: number(flags, "--timeout", 1000, TIMEOUT_MAX_MS)?,
    })
}

fn parse_id_only(command: &str, flags: &Flags) -> Result<Action, Refused> {
    let id = session_id(flags, command)?;
    let values: &[&str] = if command == "read" { &["--lines"] } else { &[] };
    allow_only(flags, values, &[], command)?;
    no_more(flags, 1)?;
    if command == "close" {
        return Ok(Action::Close { id });
    }
    let lines = number(flags, "--lines", 1, LINES_MAX)?.unwrap_or(LINES_DEFAULT);
    Ok(Action::Read {
        id,
        lines: usize::try_from(lines).unwrap_or(40),
    })
}

/// Checks the words after `dawsha agent`.
pub fn parse_agent_args(args: &[String]) -> Result<Action, Refused> {
    let Some((sub, rest)) = args.split_first() else {
        return bad("agent needs list, start, prompt, wait, read, close or skill.");
    };
    let flags = read_flags(rest)?;
    match sub.as_str() {
        "list" | "skill" => {
            if !flags.positional.is_empty()
                || !flags.values.is_empty()
                || !flags.switches.is_empty()
            {
                return bad(format!("{sub} takes no arguments."));
            }
            Ok(if sub == "list" {
                Action::List
            } else {
                Action::Skill
            })
        }
        "start" => parse_start(&flags),
        "prompt" => parse_prompt(&flags),
        "wait" => parse_wait(&flags),
        "read" | "close" => parse_id_only(sub, &flags),
        other => bad(format!(
            "Unknown agent command '{}'. Use list, start, prompt, wait, read, close or skill.",
            short(other)
        )),
    }
}
