//! The project's chosen checks, run in a task's worktree with the runner of the checks after a reply.

use crate::app::turns::checks::{commands_of, planned};
use dawsha_orchestrator::Check;
use dawsha_services::run_commands::RunOverride;
use dawsha_turns::checks::{CheckRunUpdate, CheckStatus};
use dawsha_turns::runner::TurnChecksRunner;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Longer than the runner lets all of its checks take.
const LIMIT: Duration = Duration::from_secs(100 * 60);

fn failed(name: &str, why: &str) -> Check {
    Check {
        name: name.to_string(),
        passed: false,
        output: why.to_string(),
    }
}

fn same_folder(a: &str, b: &str) -> bool {
    a.replace('\\', "/")
        .trim_end_matches('/')
        .eq_ignore_ascii_case(b.replace('\\', "/").trim_end_matches('/'))
}

/// Runs the checks named `names`, which are picked for `project`, in `worktree`. A name that cannot be found or run
/// counts as failed, so work is never passed because a check went missing.
pub fn run(project: &str, worktree: &str, names: &[String], saved: &[RunOverride]) -> Vec<Check> {
    if names.is_empty() {
        return Vec::new();
    }
    // The person's own commands of the project run in the worktree too.
    let saved: Vec<RunOverride> = saved
        .iter()
        .filter(|entry| same_folder(&entry.folder, project))
        .map(|entry| RunOverride {
            folder: worktree.to_string(),
            ..entry.clone()
        })
        .collect();
    let all = match commands_of(worktree, &saved) {
        Ok(all) => all,
        Err(error) => return names.iter().map(|name| failed(name, &error)).collect(),
    };
    let mut ids = Vec::new();
    let mut checks = Vec::new();
    for name in names {
        let found = all.iter().find(|command| {
            command.id == *name
                || command.name.eq_ignore_ascii_case(name)
                || command.display.eq_ignore_ascii_case(name)
        });
        match found {
            Some(command) => ids.push((command.id.clone(), name.clone())),
            None => checks.push(failed(name, "This check was not found in the worktree.")),
        }
    }
    if ids.is_empty() {
        return checks;
    }
    checks.extend(ran(worktree, &saved, &ids));
    checks
}

fn ran(worktree: &str, saved: &[RunOverride], ids: &[(String, String)]) -> Vec<Check> {
    let all = |why: &str| ids.iter().map(|(_, name)| failed(name, why)).collect();
    let picked: Vec<String> = ids.iter().map(|(id, _)| id.clone()).collect();
    let planned = match planned(worktree, saved, &picked) {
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
            return ids
                .iter()
                .map(|(id, name)| {
                    update
                        .results
                        .iter()
                        .find(|result| result.command_id == *id)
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
