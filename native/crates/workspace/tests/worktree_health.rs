//! Worktree health rules: safe and risky rows, filters, ticks and the chips a row shows.

mod common;

use dawsha_workspace::{
    badges_of, initial_ticks, is_removable, is_risky, is_safe, risk_reasons, ticked_all, toggled,
    visible_candidates, CleanupCandidate, WorktreeFilter,
};

fn row(path: &str) -> CleanupCandidate {
    CleanupCandidate {
        path: path.to_string(),
        branch: "feature/a".to_string(),
        merged: true,
        size_bytes: 1,
        size_capped: false,
        created_at: 0,
        dirty_files: 0,
        ignored_files: 0,
        ignored_names: Vec::new(),
        status_known: true,
        locked: false,
        missing: false,
        ahead: 0,
        has_upstream: true,
        in_use: false,
    }
}

fn labels(candidate: &CleanupCandidate) -> Vec<String> {
    badges_of(candidate)
        .into_iter()
        .map(|badge| badge.label)
        .collect()
}

#[test]
fn safe_needs_a_known_merged_clean_unpushed_free_unlocked_worktree() {
    assert!(is_safe(&row("a")));
    let mut unknown = row("a");
    unknown.status_known = false;
    assert!(!is_safe(&unknown));
    let mut unmerged = row("a");
    unmerged.merged = false;
    assert!(!is_safe(&unmerged));
    let mut dirty = row("a");
    dirty.dirty_files = 1;
    assert!(!is_safe(&dirty));
    let mut ahead = row("a");
    ahead.ahead = 2;
    assert!(!is_safe(&ahead));
    let mut locked = row("a");
    locked.locked = true;
    assert!(!is_safe(&locked));
}

#[test]
fn a_folder_that_is_gone_is_safe_whatever_else_is_true() {
    let mut gone = row("a");
    gone.missing = true;
    gone.merged = false;
    gone.dirty_files = 3;
    gone.locked = true;
    gone.status_known = false;
    assert!(is_safe(&gone));
}

#[test]
fn risky_covers_every_kind_of_work_that_could_be_lost() {
    let mut unknown = row("a");
    unknown.status_known = false;
    assert!(is_risky(&unknown));
    let mut locked = row("a");
    locked.locked = true;
    assert!(is_risky(&locked));
    let mut dirty = row("a");
    dirty.dirty_files = 1;
    assert!(is_risky(&dirty));
    let mut ahead = row("a");
    ahead.ahead = 1;
    assert!(is_risky(&ahead));
    let mut never = row("a");
    never.has_upstream = false;
    never.merged = false;
    assert!(is_risky(&never));
}

#[test]
fn not_risky_when_merged_without_upstream_or_pushed_but_not_merged() {
    let mut merged_no_upstream = row("a");
    merged_no_upstream.has_upstream = false;
    assert!(!is_risky(&merged_no_upstream));
    let mut pushed = row("a");
    pushed.merged = false;
    assert!(!is_risky(&pushed));
    assert!(!is_safe(&pushed));
}

#[test]
fn a_missing_folder_is_never_risky() {
    let mut gone = row("a");
    gone.missing = true;
    gone.dirty_files = 5;
    gone.status_known = false;
    assert!(!is_risky(&gone));
}

#[test]
fn filters_show_all_safe_or_risky_rows() {
    let safe = row("s");
    let mut risky = row("r");
    risky.dirty_files = 1;
    let mut busy = row("b");
    busy.in_use = true;
    let rows = vec![safe.clone(), risky.clone(), busy.clone()];
    assert_eq!(visible_candidates(&rows, WorktreeFilter::All).len(), 3);
    let safe_paths: Vec<&str> = visible_candidates(&rows, WorktreeFilter::Safe)
        .iter()
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(safe_paths, vec!["s"]);
    assert_eq!(visible_candidates(&rows, WorktreeFilter::Risky).len(), 1);
    let mut busy_risky = row("x");
    busy_risky.in_use = true;
    busy_risky.dirty_files = 1;
    assert_eq!(
        visible_candidates(&[busy_risky], WorktreeFilter::Risky).len(),
        1
    );
}

#[test]
fn pre_ticks_only_safe_rows_nobody_uses_and_a_missing_folder() {
    let safe = row("s");
    let mut risky = row("r");
    risky.dirty_files = 1;
    let mut busy = row("b");
    busy.in_use = true;
    let mut gone = row("g");
    gone.missing = true;
    gone.merged = false;
    assert_eq!(
        initial_ticks(&[safe, risky, busy, gone]),
        vec!["s".to_string(), "g".to_string()]
    );
}

#[test]
fn toggles_without_changing_the_old_set() {
    let safe = row("s");
    let mut risky = row("r");
    risky.dirty_files = 1;
    let ticks = initial_ticks(&[safe, risky]);
    let next = toggled(&ticks, "r", true);
    assert!(next.contains(&"r".to_string()));
    assert!(!ticks.contains(&"r".to_string()));
    assert!(!toggled(&next, "r", false).contains(&"r".to_string()));
}

#[test]
fn ticks_and_unticks_a_whole_group_skipping_rows_in_use() {
    let safe = row("s");
    let mut risky = row("r");
    risky.dirty_files = 1;
    let mut busy = row("b");
    busy.in_use = true;
    let all = ticked_all(&[], &[safe.clone(), risky.clone(), busy.clone()], true);
    assert_eq!(all, vec!["s".to_string(), "r".to_string()]);
    assert_eq!(
        ticked_all(&all, std::slice::from_ref(&safe), false),
        vec!["r".to_string()]
    );
}

#[test]
fn never_lets_a_row_in_use_be_removable() {
    let mut busy = row("b");
    busy.in_use = true;
    assert!(!is_removable(&busy));
}

#[test]
fn shows_merged_for_a_clean_merged_worktree() {
    assert_eq!(labels(&row("a")), vec!["Merged".to_string()]);
}

#[test]
fn shows_what_is_at_stake_on_a_risky_one_in_a_stable_order() {
    let mut risky = row("a");
    risky.merged = false;
    risky.has_upstream = false;
    risky.dirty_files = 2;
    risky.ahead = 1;
    risky.locked = true;
    assert_eq!(
        labels(&risky),
        vec![
            "Locked",
            "2 uncommitted files",
            "1 unpushed commit",
            "Never pushed"
        ]
    );
}

#[test]
fn shows_in_use_first_and_status_unknown_when_git_could_not_say() {
    let mut busy = row("a");
    busy.in_use = true;
    busy.merged = false;
    busy.status_known = false;
    assert_eq!(labels(&busy), vec!["In use", "Status unknown"]);
}

#[test]
fn shows_only_the_missing_folder_for_a_missing_worktree() {
    let mut gone = row("a");
    gone.missing = true;
    gone.merged = false;
    gone.dirty_files = 4;
    assert_eq!(labels(&gone), vec!["Folder missing"]);
}

#[test]
fn explains_each_risk_in_words_and_nothing_for_a_safe_row() {
    assert!(risk_reasons(&row("a")).is_empty());
    let mut unknown = row("a");
    unknown.status_known = false;
    unknown.merged = false;
    unknown.has_upstream = false;
    assert_eq!(
        risk_reasons(&unknown),
        vec![
            "its state could not be read",
            "its branch was never pushed or merged"
        ]
    );
}

#[test]
fn ignored_files_make_a_merged_clean_worktree_risky_and_not_pre_ticked() {
    let mut env = row("e");
    env.ignored_files = 1;
    env.ignored_names = vec![".env".to_string()];
    assert!(is_risky(&env));
    assert!(!is_safe(&env));
    assert_eq!(
        initial_ticks(&[env.clone(), row("ok")]),
        vec!["ok".to_string()]
    );
}

#[test]
fn ignored_files_show_the_first_name_and_count_the_rest_in_chips_and_reasons() {
    let mut env = row("e");
    env.ignored_files = 1;
    env.ignored_names = vec![".env".to_string()];
    assert!(labels(&env).contains(&"1 ignored file (.env)".to_string()));
    let mut many = row("m");
    many.ignored_files = 3;
    many.ignored_names = vec![".env".to_string(), "a".to_string(), "b".to_string()];
    assert!(labels(&many).contains(&"3 ignored files (.env and 2 more)".to_string()));
    assert_eq!(
        risk_reasons(&many),
        vec!["3 ignored files git does not track (.env and 2 more)".to_string()]
    );
}
