//! Pure worktree rules: names and ownership, list parsing, the cleanup plan and its sentences, sizes and ages.

use dawsha_workspace::{
    cleanup_plan, confirm_risks_body, confirm_risks_label, is_own_branch, is_own_worktree,
    is_preset_branch, is_preset_worktree, is_risky, is_safe, leftover_worktrees,
    parse_worktree_list, CleanupCandidate, ListedWorktree,
};

fn candidate(path: &str, branch: &str) -> CleanupCandidate {
    CleanupCandidate {
        path: path.to_string(),
        branch: branch.to_string(),
        merged: true,
        size_bytes: 214 * 1024 * 1024,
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

fn porcelain(entries: &[&[&str]]) -> String {
    entries
        .iter()
        .map(|fields| format!("{}\0\0", fields.join("\0")))
        .collect()
}

#[test]
fn reads_paths_and_branches_with_null_for_a_detached_head() {
    let text = porcelain(&[
        &["worktree C:/work/api", "HEAD aaa", "branch refs/heads/main"],
        &[
            "worktree C:/work/api-preset-abc123",
            "HEAD bbb",
            "branch refs/heads/preset/abc123",
        ],
        &["worktree C:/work/other", "HEAD ccc", "detached"],
    ]);
    let listed = parse_worktree_list(&text);
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[0].branch.as_deref(), Some("main"));
    assert_eq!(listed[1].branch.as_deref(), Some("preset/abc123"));
    assert_eq!(listed[2].branch, None);
    assert!(listed.iter().all(|tree| !tree.locked));
}

fn listed_sample() -> Vec<ListedWorktree> {
    parse_worktree_list(&porcelain(&[
        &["worktree C:/work/api", "branch refs/heads/main"],
        &[
            "worktree C:/work/api-preset-abc123",
            "branch refs/heads/preset/abc123",
        ],
        &[
            "worktree C:/work/api-compare-xyz789-a",
            "branch refs/heads/compare/xyz789-a",
        ],
        &[
            "worktree C:/work/api-preset-open111",
            "branch refs/heads/preset/open111",
        ],
        &[
            "worktree C:/work/my-own-tree",
            "branch refs/heads/feature/x",
        ],
        &[
            "worktree C:/work/api-preset-wrong1",
            "branch refs/heads/feature/y",
        ],
        &["worktree C:/work/api-preset-detach", "detached"],
    ]))
}

#[test]
fn keeps_only_dawsha_worktrees_whose_session_is_closed() {
    let open = vec!["c:\\work\\api-preset-open111\\".to_string()];
    let paths: Vec<String> = leftover_worktrees(&listed_sample(), &open)
        .into_iter()
        .map(|tree| tree.path)
        .collect();
    assert_eq!(
        paths,
        vec![
            "C:/work/api-preset-abc123".to_string(),
            "C:/work/api-compare-xyz789-a".to_string()
        ]
    );
}

#[test]
fn never_lists_the_main_checkout_even_when_it_looks_like_a_session_folder() {
    let main = vec![ListedWorktree {
        path: "C:/work/api-preset-abc123".to_string(),
        branch: Some("preset/abc123".to_string()),
        locked: false,
        head: String::new(),
    }];
    assert!(leftover_worktrees(&main, &[]).is_empty());
}

#[test]
fn plan_forces_only_risky_rows_and_deletes_only_merged_branches() {
    let clean = candidate("C:/work/api-preset-clean1", "preset/clean1");
    let mut dirty = candidate("C:/work/api-preset-dirty1", "preset/dirty1");
    dirty.dirty_files = 4;
    dirty.merged = false;
    let ticks = vec![clean.path.clone(), dirty.path.clone()];
    let plan = cleanup_plan(&[clean.clone(), dirty.clone()], &ticks, true);
    assert_eq!(plan.items.len(), 2);
    assert!(!plan.items[0].force && plan.items[0].delete_branch);
    assert!(plan.items[1].force && !plan.items[1].delete_branch);
    assert_eq!(plan.merged_branches, vec![clean.branch.clone()]);
    assert_eq!(plan.risky, vec![dirty.clone()]);
    assert_eq!(plan.folders, vec![clean.path.clone(), dirty.path.clone()]);
}

#[test]
fn plan_keeps_every_branch_unless_the_box_is_ticked() {
    let clean = candidate("C:/work/api-preset-clean1", "preset/clean1");
    let plan = cleanup_plan(
        std::slice::from_ref(&clean),
        std::slice::from_ref(&clean.path),
        false,
    );
    assert!(!plan.items[0].delete_branch);
    assert_eq!(plan.merged_branches, vec![clean.branch.clone()]);
}

#[test]
fn plan_leaves_out_unticked_rows_and_rows_a_session_uses() {
    let clean = candidate("C:/work/api-preset-clean1", "preset/clean1");
    let mut busy = candidate("C:/work/api-preset-busy1", "preset/busy1");
    busy.in_use = true;
    assert!(cleanup_plan(std::slice::from_ref(&clean), &[], true)
        .items
        .is_empty());
    assert!(cleanup_plan(
        std::slice::from_ref(&busy),
        std::slice::from_ref(&busy.path),
        true
    )
    .items
    .is_empty());
}

#[test]
fn plan_never_deletes_the_branch_of_a_detached_head() {
    let detached = candidate("C:/work/api-detached", "");
    let plan = cleanup_plan(
        std::slice::from_ref(&detached),
        std::slice::from_ref(&detached.path),
        true,
    );
    assert!(!plan.items[0].delete_branch);
}

#[test]
fn names_what_a_risky_removal_loses_in_the_message_and_on_the_button() {
    let mut one = candidate("C:/w/x", "feature/x");
    one.dirty_files = 2;
    one.ahead = 1;
    one.merged = false;
    assert_eq!(
        confirm_risks_body(std::slice::from_ref(&one)),
        "This work will be lost for good: feature/x (2 uncommitted files, 1 unpushed commit)."
    );
    assert_eq!(
        confirm_risks_label(std::slice::from_ref(&one)),
        "Remove feature/x and lose its work"
    );
    assert_eq!(
        confirm_risks_label(&[one.clone(), one.clone()]),
        "Remove 2 worktrees and lose their work"
    );
}

#[test]
fn recognises_only_dawsha_preset_and_compare_names() {
    assert!(is_preset_branch("preset/abc123"));
    assert!(is_preset_branch("preset/pr-12-fix-abc123"));
    assert!(!is_preset_branch("preset/abc"));
    assert!(!is_preset_branch("feature/abc123"));
    assert!(is_preset_worktree("C:/work/api-preset-abc123"));
    assert!(!is_preset_worktree("C:/work/api-preset-ab"));
    assert!(is_own_branch("compare/xyz789-a"));
    assert!(is_own_worktree("C:/work/api-compare-xyz789-b"));
    assert!(!is_own_worktree("C:/work/api-compare-xyz789-c"));
}

#[test]
fn risk_is_judged_from_the_candidate_facts() {
    assert!(!is_risky(&candidate("C:/w/a", "preset/a1")));
    assert!(is_safe(&candidate("C:/w/a", "preset/a1")));
}
