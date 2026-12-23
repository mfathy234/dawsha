//! The rule's chain: a settled turn runs the commands, their result goes back through the typed-message guard.

use super::{index_of, msg, name_of, run_key, Chain, RuleMsg, NETWORK};
use crate::app::chat::submit_delay_of;
use crate::app::{pr_watch, turns, App, Msg};
use crate::notify::append_history;
use crate::when_done::{
    step_rule, DoneRule, Phase, RuleAction, RuleEvent, RuleMemory, COMMIT_MESSAGE,
};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use dawsha_turns::checks::{CheckRunUpdate, CheckStatus};
use dawsha_turns::runner::PlannedCheck;
use iced::Task;
use std::path::Path;

/// Ends the chain with a failure shown in the pane and the window.
fn fail(app: &mut App, session: SessionId, error: String) {
    app.status = format!("{}: {error}", name_of(app, session));
    let chain = app.when_done.chains.entry(session).or_default();
    *chain = Chain {
        error: Some(error),
        ..Chain::default()
    };
    crate::app::live_info::sync_footers(app);
}

pub(super) fn feed(app: &mut App, session: SessionId, event: RuleEvent) -> Task<Msg> {
    let Some(index) = index_of(app, session) else {
        return Task::none();
    };
    let Some(rule) = app.panes[index].mine.rule.clone() else {
        return Task::none();
    };
    let memory = app
        .when_done
        .chains
        .get(&session)
        .map_or_else(RuleMemory::default, |chain| chain.memory);
    let (next, action) = step_rule(&rule, memory, event);
    app.when_done.ticket += 1;
    let ticket = app.when_done.ticket;
    let chain = app.when_done.chains.entry(session).or_default();
    if next != chain.memory {
        chain.memory = next;
        chain.ticket = ticket;
        chain.error = None;
    }
    match action {
        RuleAction::None => Task::none(),
        RuleAction::Run => run(app, index, ticket, &rule),
        RuleAction::Send(text) => say(app, session, &text),
        RuleAction::Commit => say(app, session, COMMIT_MESSAGE),
        RuleAction::Notify => notify(app, index),
        RuleAction::Stop { limit } => {
            if limit {
                app.status = format!(
                    "“{}” still fails its checks after {} tries. Stopped.",
                    name_of(app, session),
                    rule.tries
                );
            }
            Task::none()
        }
    }
}

/// Reads the rule's commands off the window's thread; they run when the answer comes back.
fn run(app: &mut App, index: usize, ticket: u64, rule: &DoneRule) -> Task<Msg> {
    let Some(pane) = app.panes.get(index) else {
        return Task::none();
    };
    let session = pane.snapshot.session;
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .unwrap_or_default();
    if folder.is_empty() || !is_local(Path::new(&folder)) {
        fail(app, session, NETWORK.into());
        return Task::none();
    }
    let ids = rule.command_ids.clone();
    let saved = app.settings.run_commands.clone();
    crate::work::perform(
        async move { turns::checks::planned(&folder, &saved, &ids) },
        move |result| msg(RuleMsg::Planned(session, ticket, result)),
    )
}

pub(super) fn planned(
    app: &mut App,
    session: SessionId,
    ticket: u64,
    result: Result<Vec<PlannedCheck>, String>,
) {
    let current = app
        .when_done
        .chains
        .get(&session)
        .is_some_and(|chain| chain.ticket == ticket && chain.memory.phase == Phase::Running);
    if !current || index_of(app, session).is_none() {
        return;
    }
    let checks = match result {
        Ok(checks) if checks.is_empty() => {
            let gone = "The rule's run commands are no longer in this project.";
            return fail(app, session, gone.into());
        }
        Ok(checks) => checks,
        Err(error) => return fail(app, session, error),
    };
    let held = app
        .when_done
        .runner
        .get_or_insert_with(turns::checks::new_runner);
    match held.runner.start(&run_key(session), checks) {
        Ok(run_id) => {
            if let Some(chain) = app.when_done.chains.get_mut(&session) {
                chain.run_id = run_id;
            }
        }
        Err(error) => fail(app, session, error),
    }
}

/// Types a rule's message into the agent; Enter follows after the paste delay. A shell or an ended session takes
/// nothing, and a session asking for approval or showing a menu refuses it.
fn say(app: &mut App, session: SessionId, text: &str) -> Task<Msg> {
    let Some(index) = index_of(app, session) else {
        return Task::none();
    };
    let pane = &app.panes[index];
    if pane.ended() || pane.mine.snooze.is_some() || pane.kind.agent().is_none() {
        app.when_done.stop(session);
        return Task::none();
    }
    if let Some(refusal) = pr_watch::refusal_of(pane) {
        fail(app, session, refusal);
        return Task::none();
    }
    let delay = submit_delay_of(pane.kind);
    let Some(bytes) = crate::chat::composer_bytes(text) else {
        return Task::none();
    };
    let ticket = app
        .when_done
        .chains
        .get(&session)
        .map_or(0, |chain| chain.ticket);
    app.send(Message::Input { session, bytes });
    crate::work::perform(async move { std::thread::sleep(delay) }, move |()| {
        msg(RuleMsg::Submit(session, ticket))
    })
}

/// Presses Enter, unless the chain has ended or the session stopped taking text since the message was typed.
pub(super) fn submit(app: &mut App, session: SessionId, ticket: u64) {
    let current = app
        .when_done
        .chains
        .get(&session)
        .map_or(0, |chain| chain.ticket);
    let Some(index) = index_of(app, session) else {
        return;
    };
    if current != ticket {
        return;
    }
    let pane = &app.panes[index];
    if pane.ended() || pane.mine.snooze.is_some() {
        return app.when_done.stop(session);
    }
    if let Some(refusal) = pr_watch::refusal_of(&app.panes[index]) {
        return fail(app, session, refusal);
    }
    app.send(Message::Input {
        session,
        bytes: crate::chat::SUBMIT.to_vec(),
    });
}

fn notify(app: &mut App, index: usize) -> Task<Msg> {
    let Some(pane) = app.panes.get(index) else {
        return Task::none();
    };
    let session = pane.snapshot.session;
    let text = NotificationText {
        title: format!("{} passed its checks", pane.name),
        body: "Nothing failed.".into(),
        attribution: String::new(),
    };
    app.status = format!("{}.", text.title);
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    let sound = app.settings.notification_sound;
    let now = crate::services::now_millis();
    crate::work::perform(
        async move {
            append_history(&folder, |id| {
                serde_json::json!({
                    "id": id,
                    "message": text.title,
                    "kind": "done",
                    "source": "done",
                    "at": now,
                    "read": false,
                    "target": {"type": "pane", "paneId": session.0.to_string()}
                })
            })?;
            crate::notify_toast::show(&text, !sound, session.0, None)
        },
        |result| msg(RuleMsg::Delivered(result)),
    )
}

/// The finished check runs, as rule events. Cheap when nothing runs.
pub(super) fn finished_runs(app: &mut App) -> Vec<(SessionId, RuleEvent)> {
    let Some(held) = app.when_done.runner.as_ref() else {
        return Vec::new();
    };
    let updates: Vec<CheckRunUpdate> = held.updates.try_iter().filter(|u| u.done).collect();
    updates
        .into_iter()
        .filter_map(|update| {
            let (&session, _) = app
                .when_done
                .chains
                .iter()
                .find(|(_, chain)| chain.run_id == update.run_id)?;
            if !dawsha_turns::checks::checks_finished(&update.results) {
                return None;
            }
            let passed = update
                .results
                .iter()
                .all(|r| r.status == CheckStatus::Passed);
            let output = failure_output(&update);
            Some((session, RuleEvent::ChecksDone { passed, output }))
        })
        .collect()
}

/// The tail of what the failing checks printed, as one block.
fn failure_output(update: &CheckRunUpdate) -> String {
    update
        .results
        .iter()
        .filter(|result| result.status == CheckStatus::Failed)
        .map(|result| {
            let text = if result.excerpt.is_empty() {
                &result.output
            } else {
                &result.excerpt
            };
            let text = text.trim();
            let skip = text.chars().count().saturating_sub(1500);
            let tail: String = text.chars().skip(skip).collect();
            format!("{}\n{tail}", result.display)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The turns that have just settled in the sessions with a rule. Rules of panes that are gone stop.
pub(super) fn turns_ended(app: &mut App) -> Vec<Task<Msg>> {
    let ruled: Vec<(SessionId, bool, bool)> = app
        .panes
        .iter()
        .filter(|pane| pane.mine.rule.is_some() && pane.mine.snooze.is_none() && !pane.ended())
        .map(|pane| {
            (
                pane.snapshot.session,
                pane.activity == Some(RuleState::Working),
                pane.activity == Some(RuleState::Blocked),
            )
        })
        .collect();
    let held = |session: &SessionId| ruled.iter().any(|(id, ..)| id == session);
    let gone: Vec<SessionId> = app
        .when_done
        .chains
        .keys()
        .filter(|s| !held(s))
        .copied()
        .collect();
    for session in gone {
        app.when_done.stop(session);
    }
    app.when_done.watches.retain(|session, _| held(session));
    let mut tasks = Vec::new();
    for (session, working, blocked) in ruled {
        let watch = app.when_done.watches.entry(session).or_default();
        if watch.observe(session, working, blocked) {
            tasks.push(feed(app, session, RuleEvent::TurnFinished));
        }
    }
    crate::app::live_info::sync_footers(app);
    tasks
}
