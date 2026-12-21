use dawsha_desktop::pr_watch_ui::{
    forget_missing, merge_command, merge_due, notice_text, Armed, PrWatchState,
};
use dawsha_devops::watch::{Bucket, WatchCheck, WatchState};
use std::collections::BTreeSet;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const NEXT: &str = "fedcba9876543210fedcba9876543210fedcba98";

fn state(phase: &str, head: &str, failed: usize) -> WatchState {
    WatchState {
        provider: Some("github".into()),
        pipeline: None,
        number: 12,
        title: "Fix sender".into(),
        url: "https://github.test/acme/app/pull/12".into(),
        state: "OPEN".into(),
        is_draft: false,
        head_sha: head.into(),
        head_ref: "fix/sender".into(),
        base_ref: "main".into(),
        merge_state: "CLEAN".into(),
        review_decision: String::new(),
        phase: phase.into(),
        failed_count: failed,
        failed: (0..failed)
            .map(|i| WatchCheck {
                name: format!("job {i}"),
                workflow: "CI".into(),
                bucket: Bucket::Fail,
                link: String::new(),
                run_id: "42".into(),
            })
            .collect(),
        pending: 0,
        passed: 1,
    }
}

fn armed() -> Armed {
    Armed {
        key: "42".into(),
        folder: "C:/Work/app-wt".into(),
        number: 12,
    }
}

#[test]
fn the_rule_itself_follows_electron_prnotice_and_the_window_asks_only_for_seen_pull_requests() {
    assert!(notice_text(None, &state("failed", HEAD, 1), "app").is_some());
}

#[test]
fn a_phase_change_gives_a_toast_with_the_project_as_attribution() {
    let text = notice_text(Some("running"), &state("failed", HEAD, 1), "app").expect("a notice");
    assert!(!text.title.is_empty());
    assert_eq!(text.attribution, "app");
}

#[test]
fn an_unchanged_phase_announces_nothing() {
    assert!(notice_text(Some("ready"), &state("ready", HEAD, 0), "app").is_none());
}

#[test]
fn an_armed_merge_is_due_once_per_commit() {
    let ready = state("ready", HEAD, 0);
    assert!(merge_due(&armed(), Some(&ready), None));
    assert!(!merge_due(&armed(), Some(&ready), Some(HEAD)));
    let pushed = state("ready", NEXT, 0);
    assert!(merge_due(&armed(), Some(&pushed), Some(HEAD)));
}

#[test]
fn an_armed_merge_needs_a_commit_and_a_ready_phase() {
    assert!(!merge_due(&armed(), Some(&state("ready", "", 0)), None));
    assert!(!merge_due(&armed(), Some(&state("waiting", HEAD, 0)), None));
    assert!(merge_command(&armed(), Some(&state("ready", HEAD, 0)), Some(HEAD)).is_none());
    assert!(merge_command(&armed(), Some(&state("ready", HEAD, 0)), None).is_some());
}

#[test]
fn forgetting_a_closed_session_drops_its_tried_commit() {
    let mut watch = PrWatchState::default();
    watch.tried.insert("42".into(), HEAD.into());
    watch.tried.insert("7".into(), HEAD.into());
    let alive: BTreeSet<String> = ["7".to_string()].into_iter().collect();
    forget_missing(&mut watch, &alive);
    assert!(!watch.tried.contains_key("42"));
    assert!(watch.tried.contains_key("7"));
}
