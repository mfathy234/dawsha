//! What `dawsha update-agents` would run: only agents the version check found behind, each with the command
//! that matches how it was installed. Nothing here runs anything; the window asks first.

use std::path::{Path, PathBuf};

use dawsha_core::local_path::is_local;

use crate::agent_versions::VersionRow;

/// The reply when nothing is behind.
pub const UP_TO_DATE: &str = "All installed agents are up to date.";
#[cfg(not(target_os = "macos"))]
const CLAUDE_NATIVE_INSTALL: &str = "irm https://claude.ai/install.ps1 | iex";
const AGY_BY_HAND: &str = "Install Antigravity from https://antigravity.google/, then check again.";
const NEEDS_NODE: &str = "Needs Node.js 20+ - install from nodejs.org";
const TWO_CLAUDES: &str =
    "More than one Claude Code install was found, so Dawsha will not update it. Remove one first.";

const ODD_FOLDER: &str =
    "Claude Code is in a folder whose name Dawsha cannot pass on safely. Update it with npm yourself.";

/// The update to ask about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The agents' names, as the question and its button say them.
    pub names: Vec<&'static str>,
    /// The words passed to the shell.
    pub args: Vec<String>,
}

impl Plan {
    /// "Claude Code and Codex CLI".
    pub fn named(&self) -> String {
        self.names.join(" and ")
    }

    /// The commands as the question shows them.
    pub fn commands(&self) -> String {
        self.args
            .split(|word| word == "&")
            .skip(1)
            .map(|command| {
                command
                    .iter()
                    .map(|word| {
                        if word.contains(' ') {
                            format!("\"{word}\"")
                        } else {
                            word.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// The folders holding a `claude` a terminal or the native installer would start.
pub fn claude_folders(path: Option<PathBuf>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(home) = home {
        folders.push(home.join(".local").join("bin"));
    }
    let mut seen = Vec::new();
    folders.retain(|folder| {
        let text = folder.to_string_lossy();
        let key = text.trim_end_matches(['\\', '/']).to_ascii_lowercase();
        let names: &[&str] = if cfg!(target_os = "macos") {
            &["claude"]
        } else {
            &["claude.exe", "claude.cmd"]
        };
        let found = is_local(folder)
            && !seen.contains(&key)
            && names.iter().any(|name| folder.join(name).is_file());
        if found {
            seen.push(key);
        }
        found
    });
    folders
}

/// npm's `--prefix` for an install in `folder`, unless the folder's name could change what `cmd.exe` runs.
fn prefix(folder: &Path) -> Option<[String; 2]> {
    #[cfg(target_os = "macos")]
    let folder = if folder.file_name().is_some_and(|name| name == "bin") {
        folder.parent()?
    } else {
        folder
    };
    let text = folder.to_str()?;
    #[cfg(target_os = "macos")]
    return text
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"/._@+ -".contains(&byte))
        .then(|| ["--prefix".to_string(), format!("'{text}'")]);
    #[cfg(not(target_os = "macos"))]
    (!text.contains(['"', '%', '&', '^', '|', '<', '>']))
        .then(|| ["--prefix".to_string(), text.to_string()])
}

/// The plan for the outdated agents, `None` when all are current, or why nothing may be run.
pub fn plan(rows: &[VersionRow], claude: &[PathBuf], npm: bool) -> Result<Option<Plan>, String> {
    let mut names = Vec::new();
    let mut args: Vec<String> = ["echo", "Updating", "the", "agents."]
        .map(str::to_string)
        .to_vec();
    let mut refused = None;
    for row in rows.iter().filter(|row| row.update_available) {
        let package = match row.name {
            "Claude Code" => "@anthropic-ai/claude-code@latest",
            "Codex CLI" => "@openai/codex@latest",
            _ => continue,
        };
        let mut command: Vec<String> = ["npm", "install", "-g", package]
            .map(str::to_string)
            .to_vec();
        if row.name == "Claude Code" {
            match claude {
                [folder]
                    if folder
                        .join(if cfg!(target_os = "macos") {
                            "claude"
                        } else {
                            "claude.exe"
                        })
                        .is_file()
                        && !(cfg!(target_os = "macos")
                            && folder.join("claude").canonicalize().is_ok_and(|path| {
                                path.components()
                                    .any(|part| part.as_os_str() == "node_modules")
                            })) =>
                {
                    command = ["claude", "update"].map(str::to_string).to_vec();
                }
                [folder] => match prefix(folder) {
                    Some(words) => command.extend(words),
                    None => {
                        refused = Some(ODD_FOLDER.to_string());
                        continue;
                    }
                },
                [] => {
                    command = ["claude", "update"].map(str::to_string).to_vec();
                }
                _ => {
                    refused = Some(TWO_CLAUDES.to_string());
                    continue;
                }
            }
        }
        if command[0] == "npm" && !npm {
            refused = Some(NEEDS_NODE.to_string());
            continue;
        }
        names.push(row.name);
        args.push("&".to_string());
        args.extend(command);
    }
    match (names.is_empty(), refused) {
        (false, _) => Ok(Some(Plan { names, args })),
        (true, Some(why)) => Err(why),
        (true, None) => Ok(None),
    }
}

/// The plan that installs one missing agent, or why Dawsha runs nothing for it.
pub fn install_plan(name: &'static str, npm: bool) -> Result<Plan, String> {
    #[cfg(target_os = "macos")]
    let command: &[&str] = match name {
        "Claude Code" => &["curl -fsSL https://claude.ai/install.sh | bash"],
        "Codex CLI" if npm => &["npm", "install", "-g", "@openai/codex@latest"],
        "Codex CLI" => return Err(NEEDS_NODE.to_string()),
        "Antigravity CLI" => return Err(AGY_BY_HAND.to_string()),
        _ => return Err(format!("Dawsha has no installer for {name}.")),
    };
    #[cfg(not(target_os = "macos"))]
    let command: &[&str] = match name {
        "Claude Code" => &[
            "powershell",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            CLAUDE_NATIVE_INSTALL,
        ],
        "Codex CLI" if npm => &["npm", "install", "-g", "@openai/codex@latest"],
        "Codex CLI" => return Err(NEEDS_NODE.to_string()),
        "Antigravity CLI" => return Err(AGY_BY_HAND.to_string()),
        _ => return Err(format!("Dawsha has no installer for {name}.")),
    };
    let args = ["echo", "Installing", "the", "agent.", "&"]
        .iter()
        .chain(command)
        .map(|word| word.to_string())
        .collect();
    Ok(Plan {
        names: vec![name],
        args,
    })
}

/// Reads the versions and the installs on this computer. Runs off the window's thread.
pub fn look() -> Result<Option<Plan>, String> {
    let rows = crate::agent_versions::check(true);
    let claude = claude_folders(
        std::env::var_os("PATH").map(PathBuf::from),
        std::env::var_os("USERPROFILE").map(PathBuf::from),
    );
    let npm = crate::agent_versions::resolve_executable("npm").is_some();
    plan(&rows, &claude, npm)
}
