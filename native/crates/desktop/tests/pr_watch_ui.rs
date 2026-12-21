use dawsha_desktop::pr_watch::WatchCommand;
use dawsha_desktop::pr_watch_ui::{
    apply_update, can_merge, disarm_needed, fix_command, fix_failed, forget_missing, merge_ask,
    merge_command, merge_is_due, target, Armed, PrWatchState,
};
use dawsha_devops::watch::{Bucket, WatchCheck, WatchState};
use dawsha_devops::watcher::WatchUpdate;
use std::collections::BTreeSet;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn check(name: &str) -> WatchCheck {
    WatchCheck {
        name: name.into(),
        workflow: "CI".into(),
        bucket: Bucket::Fail,
        link: String::new(),
        run_id: "42".into(),
    }
}

fn pr(number: u64, state: &str, phase: &str, failed: Vec<WatchCheck>) -> WatchState {
    WatchState {
        provider: Some("github".into()),
        pipeline: None,
        number,
        title: "Fix sender".into(),
        url: format!("https://github.test/acme/app/pull/{number}"),
        state: state.into(),
        is_draft: false,
        head_sha: HEAD.into(),
        head_ref: "fix/sender".into(),
        base_ref: "main".into(),
        merge_state: "CLEAN".into(),
        review_decision: String::new(),
        phase: phase.into(),
        failed_count: failed.len(),
        failed,
        pending: 0,
        passed: 3,
    }
}

fn armed(key: &str, number: u64) -> Armed {
    Armed {
        key: key.into(),
        folder: "C:/Work/app-wt".into(),
        number,
    }
}

fn update(key: &str, state: Option<WatchState>) -> WatchUpdate {
    WatchUpdate {
        key: key.into(),
        state,
    }
}

#[test]
fn a_session_target_watches_its_folder_and_finds_the_pull_request_from_it() {
    let watched = target("42", "C:/Work/app-wt");
    assert_eq!(watched.key, "42");
    assert_eq!(watched.folder, "C:/Work/app-wt");
    assert_eq!(watched.number, None);
    assert_eq!(watched.branch, None);
}

#[test]
fn fix_ci_is_offered_only_when_checks_failed_on_a_github_pull_request() {
    assert_eq!(fix_failed(None), None);
    assert_eq!(fix_failed(Some(&pr(12, "OPEN", "ready", vec![]))), None);
    let failing = pr(12, "OPEN", "failed", vec![check("build")]);
    assert_eq!(fix_failed(Some(&failing)), Some(vec![check("build")]));
    let mut azure = failing.clone();
    azure.provider = Some("azure".into());
    assert_eq!(fix_failed(Some(&azure)), None);
}

#[test]
fn merge_when_green_needs_an_open_github_pull_request() {
    assert!(can_merge(Some(&pr(12, "OPEN", "waiting", vec![]))));
    assert!(!can_merge(Some(&pr(12, "MERGED", "merged", vec![]))));
    assert!(!can_merge(None));
    let mut azure = pr(12, "OPEN", "ready", vec![]);
    azure.provider = Some("azure".into());
    assert!(!can_merge(Some(&azure)));
}

#[test]
fn the_merge_confirm_names_the_pull_request_and_the_command() {
    let state = pr(12, "OPEN", "ready", vec![]);
    let ask = merge_ask("42", "C:/Work/app-wt", &state);
    assert_eq!(ask.number, 12);
    assert_eq!(ask.key, "42");
    assert_eq!(ask.confirm_label, "Merge PR #12 when green");
    assert!(ask.body.contains("\"gh pr merge 12 --squash\""));
    assert!(ask.body.contains("PR #12"));
    assert!(ask.body.contains("It never force-pushes."));
}

#[test]
fn an_armed_merge_is_due_only_when_its_pull_request_is_open_and_ready() {
    let armed = armed("42", 12);
    assert!(merge_is_due(&armed, Some(&pr(12, "OPEN", "ready", vec![]))));
    assert!(!merge_is_due(
        &armed,
        Some(&pr(12, "OPEN", "waiting", vec![]))
    ));
    assert!(!merge_is_due(
        &armed,
        Some(&pr(12, "CLOSED", "ready", vec![]))
    ));
    assert!(!merge_is_due(
        &armed,
        Some(&pr(13, "OPEN", "ready", vec![]))
    ));
    assert!(!merge_is_due(&armed, None));
}

#[test]
fn an_armed_merge_is_disarmed_when_its_pull_request_closes_or_disappears() {
    let armed = armed("42", 12);
    assert!(disarm_needed(&armed, None));
    assert!(disarm_needed(
        &armed,
        Some(&pr(12, "MERGED", "merged", vec![]))
    ));
    assert!(disarm_needed(
        &armed,
        Some(&pr(12, "CLOSED", "closed", vec![]))
    ));
    assert!(disarm_needed(
        &armed,
        Some(&pr(13, "OPEN", "ready", vec![]))
    ));
    assert!(!disarm_needed(
        &armed,
        Some(&pr(12, "OPEN", "waiting", vec![]))
    ));
}

#[test]
fn an_update_that_closes_the_pull_request_returns_and_removes_its_armed_merge() {
    let mut state = PrWatchState::default();
    state.armed.insert("42".into(), armed("42", 12));
    state
        .states
        .insert("42".into(), pr(12, "OPEN", "waiting", vec![]));

    let closed = apply_update(
        &mut state,
        update("42", Some(pr(12, "MERGED", "merged", vec![]))),
    );
    assert_eq!(closed, Some(armed("42", 12)));
    assert!(state.armed.is_empty());
    assert_eq!(state.states["42"].state, "MERGED");
}

#[test]
fn an_update_that_keeps_the_pull_request_open_keeps_the_armed_merge() {
    let mut state = PrWatchState::default();
    state.armed.insert("42".into(), armed("42", 12));
    let kept = apply_update(
        &mut state,
        update("42", Some(pr(12, "OPEN", "waiting", vec![]))),
    );
    assert_eq!(kept, None);
    assert!(state.armed.contains_key("42"));
}

#[test]
fn a_lost_pull_request_clears_its_state() {
    let mut state = PrWatchState::default();
    state
        .states
        .insert("42".into(), pr(12, "OPEN", "ready", vec![]));
    let gone = apply_update(&mut state, update("42", None));
    assert_eq!(gone, None);
    assert!(!state.states.contains_key("42"));
}

#[test]
fn closed_sessions_leave_no_state_behind() {
    let mut state = PrWatchState::default();
    state
        .states
        .insert("1".into(), pr(1, "OPEN", "ready", vec![]));
    state
        .states
        .insert("2".into(), pr(2, "OPEN", "ready", vec![]));
    state.armed.insert("2".into(), armed("2", 2));
    state.fixing.insert("2".into());
    let alive: BTreeSet<String> = ["2".to_string()].into_iter().collect();
    forget_missing(&mut state, &alive);
    assert!(!state.states.contains_key("1"));
    assert!(state.states.contains_key("2"));
    assert!(state.armed.contains_key("2"));
    assert!(state.fixing.contains("2"));
}

#[test]
fn fix_ci_sends_the_failed_checks_once_while_the_fix_is_running() {
    let mut state = PrWatchState::default();
    state
        .states
        .insert("42".into(), pr(12, "OPEN", "failed", vec![check("build")]));
    let first = fix_command(&mut state, "42", "C:/Work/app-wt");
    assert_eq!(
        first,
        Some(WatchCommand::Fix {
            key: "42".into(),
            folder: "C:/Work/app-wt".into(),
            number: 12,
            failed: vec![check("build")],
        })
    );
    assert_eq!(fix_command(&mut state, "42", "C:/Work/app-wt"), None);
    state.fixing.remove("42");
    assert!(fix_command(&mut state, "42", "C:/Work/app-wt").is_some());
}

#[test]
fn fix_ci_does_nothing_when_no_check_failed() {
    let mut state = PrWatchState::default();
    state
        .states
        .insert("42".into(), pr(12, "OPEN", "ready", vec![]));
    assert_eq!(fix_command(&mut state, "42", "C:/Work/app-wt"), None);
    assert!(state.fixing.is_empty());
}

#[test]
fn a_due_merge_names_the_commit_the_pull_request_has_now() {
    let armed = armed("42", 12);
    let ready = pr(12, "OPEN", "ready", vec![]);
    assert_eq!(
        merge_command(&armed, Some(&ready), None),
        Some(WatchCommand::Merge {
            key: "42".into(),
            folder: "C:/Work/app-wt".into(),
            number: 12,
            head_sha: HEAD.into(),
            command: "gh pr merge <n> --squash".into(),
        })
    );
    assert_eq!(
        merge_command(&armed, Some(&pr(12, "OPEN", "waiting", vec![])), None),
        None
    );
}
