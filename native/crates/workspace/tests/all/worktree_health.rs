//! Worktree health rules: safe and risky rows, filters, ticks and the chips a row shows.

use dawsha_workspace::{
    initial_ticks, is_removable, is_risky, is_safe, ticked_all, CleanupCandidate,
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
        hidden_edits: false,
        status_known: true,
        locked: false,
        missing: false,
        ahead: 0,
        has_upstream: true,
        in_use: false,
    }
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
fn a_folder_that_is_gone_is_safe_whatever_else_is_true() {
    let mut gone = row("a");
    gone.missing = true;
    gone.merged = false;
    gone.dirty_files = 3;
    gone.locked = true;
    gone.status_known = false;
    assert!(is_safe(&gone));
}
