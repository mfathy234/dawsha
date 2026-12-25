//! The project's chosen checks, run in a task's worktree with the runner of the checks after a reply. What a check runs
//! comes from the person's own project folder; when the worktree defines it differently, it runs only once the person
//! agrees, because it runs with Dawsha's rights.

use crate::app::turns::checks::commands_of;
use dawsha_orchestrator::Check;
use dawsha_services::run_commands::{RunCommand, RunOverride};
use dawsha_services::run_launch::prepare_run_command;
use dawsha_services::run_paths::{plain_path, run_path};
use dawsha_turns::checks::{CheckRunUpdate, CheckStatus};
use dawsha_turns::runner::{Launch, PlannedCheck, TurnChecksRunner};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Longer than the runner lets all of its checks take.
const LIMIT: Duration = Duration::from_secs(100 * 60);
/// Files that change what a command of the same name does.
const CONFIGS: [&str; 7] = [
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".pnpmfile.cjs",
    "bunfig.toml",
    "Directory.Build.props",
    "Directory.Build.targets",
];
/// What a command the person wrote may hand its work to.
const RUNNERS: [&str; 8] = [
    "package.json",
    "Makefile",
    "makefile",
    "GNUmakefile",
    "justfile",
    "Taskfile.yml",
    ".cargo/config.toml",
    ".cargo/config",
];

/// What the worktree defines differently from the project, and a name for exactly that difference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    pub files: Vec<String>,
    pub digest: String,
}

/// Where the checks run and what the person already said about rewritten definitions.
#[derive(Debug, Clone, Copy)]
pub struct Folders<'a> {
    pub project: &'a Path,
    /// The same folder inside the task's worktree.
    pub work: &'a Path,
    pub agreed: &'a [String],
    pub refused: &'a [String],
}

fn failed(name: &str, why: &str) -> Check {
    Check {
        name: name.to_string(),
        passed: false,
        output: why.to_string(),
    }
}

/// A file as far as it defines a command: of a package.json only the scripts, of others the text whatever its line
/// endings. None when it is not there.
fn definition(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes).replace('\r', "");
    if file.file_name().is_some_and(|name| name == "package.json") {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            let part = |name: &str| value.get(name).map(ToString::to_string).unwrap_or_default();
            return Some(format!("{}\n{}", part("scripts"), part("packageManager")));
        }
    }
    Some(text)
}

/// The files that say what `command` runs, relative to the project.
fn defining(command: &RunCommand, folders: Folders) -> Vec<String> {
    let cwd = command.cwd.replace('\\', "/");
    let cwd = cwd.trim_matches('/');
    let cwd = if cwd == "." { "" } else { cwd };
    let parts: Vec<&str> = cwd.split('/').filter(|part| !part.is_empty()).collect();
    let above = (0..=parts.len()).map(|n| parts[..n].join("/"));
    let join = |folder: &str, name: &str| {
        if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        }
    };
    let mut files: Vec<String> = above
        .clone()
        .flat_map(|folder| CONFIGS.map(|name| join(&folder, name)))
        .collect();
    match &command.shell_command {
        // Written by the person: the usual task runners, and every file the line names.
        Some(line) => {
            files.extend(above.flat_map(|folder| RUNNERS.map(|name| join(&folder, name))));
            files.extend(
                line.split(|c: char| c.is_whitespace() || "\"'=;&|<>()".contains(c))
                    .map(|word| word.replace('\\', "/"))
                    .map(|word| word.trim_start_matches("./").to_string())
                    .filter(|word| dawsha_services::run_commands::safe_run_relative_path(word))
                    .map(|word| join(cwd, &word))
                    .filter(|file| {
                        folders.project.join(file).is_file() || folders.work.join(file).is_file()
                    }),
            );
        }
        None => files.push(command.source.replace('\\', "/")),
    }
    files.sort();
    files.dedup();
    files
}

/// Runs the checks named `names`, which are picked for the project. A name that cannot be found or run counts as
/// failed, so work is never passed because a check went missing.
pub fn run(
    folders: Folders,
    names: &[String],
    saved: &[RunOverride],
) -> (Vec<Check>, Option<Rewritten>) {
    if names.is_empty() {
        return (Vec::new(), None);
    }
    let every = |why: &str| names.iter().map(|name| failed(name, why)).collect();
    let all = match commands_of(&folders.project.to_string_lossy(), saved) {
        Ok(all) => all,
        Err(error) => return (every(&error), None),
    };
    let mut chosen = Vec::new();
    let mut checks = Vec::new();
    for name in names {
        let found = all.iter().find(|command| {
            command.id == *name
                || command.name.eq_ignore_ascii_case(name)
                || command.display.eq_ignore_ascii_case(name)
        });
        match found {
            Some(command) => chosen.push((command, name.clone())),
            None => checks.push(failed(name, "This check is not in your project folder.")),
        }
    }
    let changed: BTreeMap<String, Option<String>> = chosen
        .iter()
        .flat_map(|(command, _)| defining(command, folders))
        .filter_map(|file| {
            let own = definition(&folders.work.join(&file));
            (own != definition(&folders.project.join(&file))).then_some((file, own))
        })
        .collect();
    if !changed.is_empty() {
        let digest =
            format!("{:x}", Sha256::digest(format!("{changed:?}").as_bytes()))[..12].to_string();
        let files: Vec<String> = changed.into_keys().collect();
        let list = files.join(", ");
        if folders.refused.contains(&digest) {
            let why = format!(
                "You did not get the person's yes for the change to how this check runs. Put {list} back."
            );
            return (every(&why), None);
        }
        if !folders.agreed.contains(&digest) {
            let why = format!(
                "The worktree defines this check differently from the project folder ({list}), so it was not run."
            );
            return (every(&why), Some(Rewritten { files, digest }));
        }
    }
    if !chosen.is_empty() {
        checks.extend(ran(folders.work, &chosen));
    }
    (checks, None)
}

fn planned(work: &Path, chosen: &[(&RunCommand, String)]) -> Result<Vec<PlannedCheck>, String> {
    let root = std::fs::canonicalize(work).map_err(|error| error.to_string())?;
    let root = plain_path(root);
    let checks = chosen.iter().filter_map(|(command, _)| {
        let cwd = run_path(&root, &command.cwd, true).ok()?;
        let launch = prepare_run_command(command)
            .map(|spec| match spec.shell {
                Some(_) => Launch::Shell { command: spec.file },
                None => Launch::Program {
                    file: spec.file,
                    args: spec.args,
                },
            })
            .map_err(|error| error.to_string());
        Some(PlannedCheck {
            command_id: command.id.clone(),
            display: command.display.clone(),
            cwd,
            launch,
        })
    });
    Ok(checks.collect())
}

fn ran(work: &Path, chosen: &[(&RunCommand, String)]) -> Vec<Check> {
    let all = |why: &str| chosen.iter().map(|(_, name)| failed(name, why)).collect();
    let planned = match planned(work, chosen) {
        Ok(planned) => planned,
        Err(error) => return all(&error),
    };
    let (sender, updates) = mpsc::channel::<CheckRunUpdate>();
    let sender = Mutex::new(sender);
    let runner = TurnChecksRunner::new(Arc::new(move |update| {
        if let Ok(sender) = sender.lock() {
            let _ = sender.send(update);
        }
    }));
    if let Err(error) = runner.start("orchestrator", planned) {
        return all(&error);
    }
    loop {
        let Ok(update) = updates.recv_timeout(LIMIT) else {
            runner.dispose();
            return all("The checks did not finish.");
        };
        if update.done {
            return chosen
                .iter()
                .map(|(command, name)| {
                    update
                        .results
                        .iter()
                        .find(|result| result.command_id == command.id)
                        .map_or_else(
                            || failed(name, "This check did not run."),
                            |result| Check {
                                name: name.clone(),
                                passed: result.status == CheckStatus::Passed,
                                output: result.output.clone(),
                            },
                        )
                })
                .collect();
        }
    }
}
