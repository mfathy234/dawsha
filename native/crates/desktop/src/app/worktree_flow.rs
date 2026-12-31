//! "In a new worktree": the branch picker, the worktree it makes, the setup command that runs in that worktree as a visible
//! pane, and the agent that starts once the setup succeeds. Git and the setup's spawn run off the window's thread where they
//! block; this module applies what they report.

use iced::Task;
use std::time::{Duration, Instant, SystemTime};

use super::launch::{spawn_launcher, spawn_opening};
use super::pr_watch::{insert_into_pane, type_into_pane};
use super::{App, Msg};
use crate::pane::Pane;
use crate::worktree_launch::{
    create_existing_worktree, create_worktree, short_id, start_for, started_text, NO_FOLDER,
};
use crate::worktree_picker::{list_branches, BranchMsg, BranchPicker, PickRow};
use crate::worktree_setup::{
    command_for, forget_pending, setup_result, Account, Opening, SetupRun,
};
use dawsha_core::{ids::SessionId, message::Message};
use dawsha_workspace::{create_setup_command, SetupCommand};

/// How long a worktree's agent is given to start before the queued prompt is typed into it.
const PROMPT_DELAY: Duration = Duration::from_secs(4);
/// How long a queued prompt waits for its agent's pane to appear before it is dropped.
const PROMPT_WAIT: Duration = Duration::from_secs(120);

/// A prompt waiting for the agent it opens with: typed into the pane once the agent has had time to start.
pub struct PendingPrompt {
    /// The worktree folder the agent starts in.
    pub cwd: String,
    /// The prompt to type once the agent is running.
    pub text: String,
    /// When the prompt was queued; it is dropped if no agent appears in time.
    pub queued: Instant,
    /// When the agent's pane was first seen, so the prompt waits a moment for it to start.
    pub seen: Option<Instant>,
    /// Whether Enter is pressed after typing it.
    pub submit: bool,
    /// Sessions that were already running, which the prompt is not meant for.
    pub skip: Vec<SessionId>,
    /// Whether the prompt is a command line for a shell, not words for an agent.
    pub shell: bool,
}

/// The "In a new worktree" button: lists the folder's branches, and the picker opens with them.
pub(super) fn start_in_worktree(app: &mut App, index: usize, account: Account) -> Task<Msg> {
    let Some(folder) = app
        .settings
        .folder
        .clone()
        .filter(|folder| !folder.is_empty())
    else {
        app.status = NO_FOLDER.to_string();
        return Task::none();
    };
    let listed = folder.clone();
    crate::work::perform(async move { list_branches(&listed) }, move |result| {
        Msg::BranchPicker(BranchMsg::Listed {
            index,
            account,
            folder,
            result,
        })
    })
}

/// Handles one message of the branch picker.
pub(super) fn branch_update(app: &mut App, message: BranchMsg) -> Task<Msg> {
    match message {
        BranchMsg::Listed {
            index,
            account,
            folder,
            result,
        } => match result {
            Ok(list) => {
                app.branch_picker = Some(BranchPicker {
                    index,
                    account,
                    folder,
                    list,
                    query: String::new(),
                });
                Task::none()
            }
            Err(error) => {
                app.status = error;
                Task::none()
            }
        },
        BranchMsg::Query(query) => {
            if let Some(picker) = app.branch_picker.as_mut() {
                picker.query = query;
            }
            Task::none()
        }
        BranchMsg::Cancel => {
            app.branch_picker = None;
            Task::none()
        }
        BranchMsg::Pick(row) => pick(app, row),
        BranchMsg::UseExisting(row) => pick_existing(app, row),
    }
}

fn pick(app: &mut App, row: PickRow) -> Task<Msg> {
    let Some(picker) = app.branch_picker.take() else {
        return Task::none();
    };
    app.status = format!("Making a worktree on {}…", row.name());
    let short = short_id(SystemTime::now());
    let folder = picker.folder.clone();
    let (index, account) = (picker.index, picker.account);
    let made_in = picker.folder;
    crate::work::perform(
        async move {
            let start = start_for(&folder, &row)?;
            create_worktree(&folder, &short, Some(&start))
        },
        move |result| Msg::WorktreeMade(index, account, made_in, result),
    )
}

fn pick_existing(app: &mut App, row: PickRow) -> Task<Msg> {
    let PickRow::Existing { name, .. } = row else {
        return Task::none();
    };
    let Some(picker) = app.branch_picker.take() else {
        return Task::none();
    };
    app.status = format!("Making a worktree on {name}…");
    let short = short_id(SystemTime::now());
    let folder = picker.folder;
    let made_in = folder.clone();
    let (index, account) = (picker.index, picker.account);
    crate::work::perform(
        async move { create_existing_worktree(&folder, &short, &name) },
        move |result| Msg::WorktreeMade(index, account, made_in, result),
    )
}

/// The worktree is made: its setup runs first when the folder has one, then the agent starts in it.
pub(super) fn worktree_made(
    app: &mut App,
    index: usize,
    account: Account,
    folder: String,
    result: Result<dawsha_workspace::SessionWorktree, String>,
) -> Task<Msg> {
    match result {
        Ok(made) => {
            app.status = started_text(&made.branch);
            let opening = Opening {
                account,
                ..Opening::default()
            };
            launch_in_worktree_as(app, index, &folder, made.path, None, opening);
            Task::none()
        }
        Err(error) => {
            app.status = error;
            Task::none()
        }
    }
}

/// Starts the agent in a new worktree: directly, or after the folder's setup command has succeeded in it.
pub(super) fn launch_in_worktree(
    app: &mut App,
    index: usize,
    folder: &str,
    cwd: String,
    prompt: Option<String>,
) {
    let opening = Opening::default();
    launch_in_worktree_as(app, index, folder, cwd, prompt, opening);
}

/// [`launch_in_worktree`] opening the way a dialog asked.
pub(super) fn launch_in_worktree_as(
    app: &mut App,
    index: usize,
    folder: &str,
    cwd: String,
    prompt: Option<String>,
    opening: Opening,
) {
    let Some(script) = command_for(&app.settings, folder).map(str::to_string) else {
        forget_pending(&cwd);
        start_agent_as(app, index, cwd, prompt, opening);
        return;
    };
    match create_setup_command(&script) {
        Ok(command) => {
            spawn_setup(app, &command, &cwd);
            app.setup_runs.push(SetupRun {
                cwd,
                index,
                prompt,
                opening,
                command,
                seen: false,
                failed: false,
                ignored_session: None,
            });
            app.status = "Running the worktree setup in its own pane.".to_string();
        }
        Err(error) => app.status = error,
    }
}

fn spawn_setup(app: &mut App, command: &SetupCommand, cwd: &str) {
    let (cols, rows) = super::panes::next_size(app);
    app.send(Message::Spawn {
        program: command.file.clone(),
        args: command.args.clone(),
        cols,
        rows,
        cwd: cwd.to_string(),
    });
}

pub(super) fn start_agent(app: &mut App, index: usize, cwd: String, prompt: Option<String>) {
    start_agent_as(app, index, cwd, prompt, Opening::default());
}

/// [`start_agent`] opening the way a dialog asked.
pub(super) fn start_agent_as(
    app: &mut App,
    index: usize,
    cwd: String,
    prompt: Option<String>,
    opening: Opening,
) {
    let skip = app.panes.iter().map(|p| p.snapshot.session).collect();
    spawn_opening(app, index, cwd.clone(), opening);
    let shell = index == 0;
    if let Some(text) = prompt {
        app.pending_prompts.push(PendingPrompt {
            cwd,
            text,
            queued: Instant::now(),
            seen: None,
            submit: true,
            skip,
            shell,
        });
    }
}

/// Starts launcher `index` in the chosen folder and types `text` into it without sending it.
pub(super) fn start_unsent(app: &mut App, index: usize, text: String) {
    let cwd = app.settings.folder.clone().unwrap_or_default();
    start_unsent_in(app, index, text, cwd);
}

/// [`start_unsent`] in a chosen folder.
pub(super) fn start_unsent_in(app: &mut App, index: usize, text: String, cwd: String) {
    let skip = app.panes.iter().map(|p| p.snapshot.session).collect();
    spawn_launcher(app, index, Vec::new(), cwd.clone());
    app.pending_prompts.push(PendingPrompt {
        cwd,
        text,
        queued: Instant::now(),
        seen: None,
        submit: false,
        skip,
        shell: false,
    });
}

/// Whether a pane runs in the folder, comparing case-insensitively and ignoring a trailing separator.
pub(super) fn pane_in_folder(pane: &Pane, folder: &str) -> bool {
    pane.launch.as_ref().is_some_and(|launch| {
        launch
            .cwd
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(folder.trim_end_matches(['\\', '/']))
    })
}

/// Starts the agent of each setup run whose setup pane exited with 0; a failed setup keeps its worktree and the agent waits.
pub(super) fn setup_tick(app: &mut App) {
    let runs = std::mem::take(&mut app.setup_runs);
    for mut run in runs {
        let pane = app.panes.iter().find(|pane| {
            pane_in_folder(pane, &run.cwd) && Some(pane.snapshot.session) != run.ignored_session
        });
        match pane {
            None if run.seen => {
                app.status =
                    "The worktree setup was closed before it finished; the agent did not start."
                        .to_string();
                super::race::setup_failed(
                    app,
                    &run.cwd,
                    "The worktree setup was closed before it finished.",
                );
            }
            None => app.setup_runs.push(run),
            Some(pane) => {
                run.seen = true;
                run.ignored_session = None;
                match setup_result(pane.exit) {
                    None => app.setup_runs.push(run),
                    Some(true) => {
                        forget_pending(&run.cwd);
                        app.status = "The worktree setup finished; starting the agent.".to_string();
                        start_agent_as(app, run.index, run.cwd, run.prompt, run.opening);
                    }
                    Some(false) => {
                        app.status = "The worktree setup failed; the agent did not start. Its pane shows the output.".to_string();
                        let setup = pane.snapshot.session;
                        super::race::setup_failed(
                            app,
                            &run.cwd,
                            "The worktree setup failed. Its pane shows the output.",
                        );
                        run.failed = true;
                        run.ignored_session = Some(setup);
                        app.setup_runs.push(run);
                    }
                }
            }
        }
    }
}

/// Starts the failed setup command again in its original worktree and waits for its new pane.
pub(super) fn retry_setup(app: &mut App, cwd: &str) {
    let Some(index) = app
        .setup_runs
        .iter()
        .position(|run| run.cwd == cwd && run.failed)
    else {
        return;
    };
    let (program, args, run_cwd) = {
        let run = &app.setup_runs[index];
        (
            run.command.file.clone(),
            run.command.args.clone(),
            run.cwd.clone(),
        )
    };
    let (cols, rows) = super::panes::next_size(app);
    app.send(Message::Spawn {
        program,
        args,
        cols,
        rows,
        cwd: run_cwd,
    });
    let run = &mut app.setup_runs[index];
    run.failed = false;
    run.seen = false;
    app.status = "Retrying worktree setup.".to_string();
}

/// Starts the waiting agent for a worktree whose setup failed, keeping its queued prompt.
pub(super) fn start_anyway(app: &mut App, cwd: &str) {
    let Some(index) = app
        .setup_runs
        .iter()
        .position(|run| run.cwd == cwd && run.failed)
    else {
        return;
    };
    let run = app.setup_runs.remove(index);
    forget_pending(&run.cwd);
    app.status = "Starting the agent without completing worktree setup.".to_string();
    start_agent_as(app, run.index, run.cwd, run.prompt, run.opening);
}

/// How long an agent may show a question before its queued prompt is given up.
const PROMPT_GIVE_UP: Duration = Duration::from_secs(600);

/// Whether the agent in `pane` shows its input box and asks nothing, so a prompt typed now lands there.
fn ready_for_text(pane: &Pane) -> bool {
    if pane.kind.agent().is_none() {
        return true;
    }
    let lines = pane.live_lines();
    let tail = crate::pane::status_tail(lines);
    let screen = tail.to_lowercase();
    let asking = [
        "do you trust",
        "trust this folder",
        "enter to confirm",
        "enter to continue",
    ];
    !asking.iter().any(|words| screen.contains(words))
        && crate::app::pr_watch::refusal_of(pane).is_none()
        && crate::pane::read_activity(pane, &[]) != Some(dawsha_status::rules::RuleState::Blocked)
        && crate::agent_control::flows::agent_ready(&tail)
}

/// Types each queued prompt into its agent once the agent has had time to start, and drops the ones that can no longer go.
pub(super) fn prompt_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let queued = std::mem::take(&mut app.pending_prompts);
    let mut ready = Vec::new();
    // Two prompts queued for one folder go to two panes, one each.
    let mut taken = Vec::new();
    let mut sent = Vec::new();
    for mut item in queued {
        let index = app.panes.iter().position(|pane| {
            pane.kind.agent().is_none() == item.shell
                && !pane.ended()
                && !taken.contains(&pane.snapshot.session)
                && !item.skip.contains(&pane.snapshot.session)
                && (item.cwd.is_empty() || pane_in_folder(pane, &item.cwd))
        });
        match index {
            Some(index) => {
                let session = app.panes[index].snapshot.session;
                taken.push(session);
                // Typed now, it would land in the sign-in; the wait begins after it.
                if super::own_account::signing_in(app, &app.panes[index]) {
                    app.pending_prompts.push(item);
                    continue;
                }
                let seen = *item.seen.get_or_insert(now);
                let waited = now.duration_since(seen);
                if waited >= PROMPT_GIVE_UP && !ready_for_text(&app.panes[index]) {
                    app.status =
                        "The first message was not typed: the agent never showed its input."
                            .to_string();
                } else if waited >= PROMPT_DELAY && ready_for_text(&app.panes[index]) {
                    sent.push((item.cwd.clone(), session));
                    ready.push((index, item.text, item.submit));
                } else {
                    app.pending_prompts.push(item);
                }
            }
            None if item.seen.is_none() && now.duration_since(item.queued) < PROMPT_WAIT => {
                app.pending_prompts.push(item);
            }
            None => {}
        }
    }
    for item in &mut app.pending_prompts {
        let used = sent.iter().filter(|(cwd, _)| *cwd == item.cwd);
        item.skip.extend(used.map(|(_, session)| *session));
    }
    let tasks: Vec<Task<Msg>> = ready
        .into_iter()
        .filter_map(|(index, text, submit)| {
            if submit {
                return type_into_pane(app, index, &text);
            }
            if let Err(refusal) = insert_into_pane(app, index, &text) {
                app.status = refusal;
            }
            None
        })
        .collect();
    Task::batch(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::Kind;
    use dawsha_core::snapshot::{Cursor, Snapshot};

    fn showing(lines: &[&str]) -> Pane {
        let snapshot = Snapshot {
            session: SessionId(1),
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: lines.iter().map(|line| line.to_string()).collect(),
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        };
        Pane::new(snapshot, Kind::Claude)
    }

    #[test]
    fn a_queued_prompt_waits_while_the_agent_asks_about_trust() {
        let asking = showing(&[
            "Do you trust the files in this folder?",
            "❯ 1. Yes, proceed",
            "  2. No, exit",
            "Enter to confirm · Esc to cancel",
        ]);
        assert!(!ready_for_text(&asking));
        assert!(!ready_for_text(&showing(&["Starting…"])));
        let ready = showing(&["❯ Try \"fix lint errors\"", "  ? for shortcuts"]);
        assert!(ready_for_text(&ready));
    }
}
