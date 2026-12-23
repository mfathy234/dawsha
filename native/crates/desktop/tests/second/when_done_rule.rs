//! A "when done" rule fires once, only for turns it saw, never into an approval, and not at all once it is gone.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::when_done::{set_rule, tick};
use dawsha_desktop::app::{apply, App};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::when_done::{
    step_rule, DoneRule, Phase, RuleAction, RuleEvent, RuleMemory, RulePass,
};
use dawsha_status::rules::RuleState;
use dawsha_supervisor::pane_env::Launch;
use std::time::{Duration, Instant};

const SESSION: SessionId = SessionId(7);
const RUNNING: &str = "Running checks…";
const WAITING: &str = "When done: checks on";

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude.exe".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SESSION,
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    let folder = std::env::temp_dir().join(format!("dawsha-when-done-{}", std::process::id()));
    app.panes[0].launch = Some(Launch {
        pid: 1,
        started_at: 1,
        cwd: folder.to_string_lossy().into_owned(),
    });
    app
}

fn rule() -> DoneRule {
    DoneRule {
        command_ids: vec!["npm:test".into()],
        tries: 3,
        on_pass: RulePass::Nothing,
    }
}

/// Looks at the pane once per beat, the way the window does, in the given states.
fn look(app: &mut App, clock: &mut Instant, states: &[RuleState]) {
    for state in states {
        app.panes[0].activity = Some(*state);
        *clock += Duration::from_secs(1);
        // The tasks read the folder and are not run here.
        drop(tick(app, *clock));
    }
}

fn line(app: &App) -> Option<String> {
    app.rule_line(0).map(|(line, _)| line)
}

#[test]
fn a_rule_fires_once_and_not_for_a_turn_that_ended_before_it_was_set() {
    use RuleState::{Idle, Working};
    let (mut app, mut clock) = (app(), Instant::now());
    look(&mut app, &mut clock, &[Working, Idle, Idle]);

    set_rule(&mut app, SESSION, Some(rule()));
    look(&mut app, &mut clock, &[Idle, Idle, Idle]);
    assert_eq!(line(&app).as_deref(), Some(WAITING));

    look(&mut app, &mut clock, &[Working, Idle, Idle, Idle, Idle]);
    assert_eq!(line(&app).as_deref(), Some(RUNNING));
}

#[test]
fn a_rule_never_fires_into_a_session_waiting_for_approval() {
    use RuleState::{Blocked, Idle, Working};
    let (mut app, mut clock) = (app(), Instant::now());
    set_rule(&mut app, SESSION, Some(rule()));
    look(&mut app, &mut clock, &[Working, Blocked, Blocked, Blocked]);
    assert_eq!(line(&app).as_deref(), Some(WAITING));
    look(&mut app, &mut clock, &[Idle, Idle, Idle]);
    assert_eq!(line(&app).as_deref(), Some(WAITING));
}

#[test]
fn a_cancelled_rule_or_a_closed_session_does_nothing() {
    use RuleState::{Idle, Working};
    let (mut app, mut clock) = (app(), Instant::now());
    set_rule(&mut app, SESSION, Some(rule()));
    look(&mut app, &mut clock, &[Working]);
    set_rule(&mut app, SESSION, None);
    look(&mut app, &mut clock, &[Idle, Idle, Idle]);
    assert_eq!(line(&app), None);

    set_rule(&mut app, SESSION, Some(rule()));
    look(&mut app, &mut clock, &[Working]);
    app.panes.clear();
    for _ in 0..3 {
        clock += Duration::from_secs(1);
        assert_eq!(tick(&mut app, clock).units(), 0);
    }
}

#[test]
fn the_turn_after_the_commit_message_ends_the_chain() {
    let rule = DoneRule {
        on_pass: RulePass::Commit,
        ..rule()
    };
    let passed = RuleEvent::ChecksDone {
        passed: true,
        output: String::new(),
    };
    let (running, _) = step_rule(&rule, RuleMemory::default(), RuleEvent::TurnFinished);
    let (asked, action) = step_rule(&rule, running, passed);
    assert_eq!(
        (asked.phase, action),
        (Phase::Committing, RuleAction::Commit)
    );

    let after = step_rule(&rule, asked, RuleEvent::TurnFinished);
    assert_eq!(after, (RuleMemory::default(), RuleAction::None));
    let typed = step_rule(&rule, asked, RuleEvent::UserInput);
    assert_eq!(typed.0, RuleMemory::default());
}
