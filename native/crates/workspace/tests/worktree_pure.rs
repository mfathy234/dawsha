//! Pure worktree rules: names and ownership, list parsing, the cleanup plan and its sentences, sizes and ages.

mod common;

use dawsha_workspace::{
    branch_option_label, candidate_detail, cleanup_plan, cleanup_title, confirm_removal_body,
    confirm_removal_title, confirm_risks_body, confirm_risks_label, format_age, format_size,
    is_own_branch, is_own_worktree, is_preset_branch, is_preset_worktree, is_risky, is_safe,
    leftover_worktrees, parse_worktree_list, preset_worktree_names, remove_label,
    should_offer_cleanup, work_item_branch_label, CleanupCandidate, ListedWorktree,
    RISKY_REMOVAL_NOTE, SAFE_REMOVAL_NOTE,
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

#[test]
fn reads_the_lock_with_or_without_a_reason() {
    let text = porcelain(&[
        &["worktree C:/work/api", "branch refs/heads/main"],
        &["worktree C:/work/a", "branch refs/heads/a", "locked"],
        &[
            "worktree C:/work/b",
            "branch refs/heads/b",
            "locked on a usb stick",
        ],
        &["worktree C:/work/c", "branch refs/heads/c"],
    ]);
    let locks: Vec<bool> = parse_worktree_list(&text)
        .iter()
        .map(|tree| tree.locked)
        .collect();
    assert_eq!(locks, vec![false, true, true, false]);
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
fn words_the_buttons_titles_and_notes_as_the_app_does() {
    assert_eq!(remove_label(1), "Remove 1 worktree");
    assert_eq!(remove_label(3), "Remove 3 worktrees");
    assert_eq!(
        cleanup_title("api-gateway"),
        "Clean up worktrees in api-gateway"
    );
    assert_eq!(confirm_removal_title(3), "Remove 3 worktrees?");
    let safe = cleanup_plan(
        &[candidate("C:/w/a", "preset/a1")],
        &["C:/w/a".to_string()],
        false,
    );
    assert_eq!(confirm_removal_body(&safe), SAFE_REMOVAL_NOTE);
    assert!(
        SAFE_REMOVAL_NOTE.contains("The folders are deleted, including ignored files such as .env")
    );
    let mut risky = candidate("C:/w/b", "preset/b1");
    risky.dirty_files = 2;
    risky.merged = false;
    let plan = cleanup_plan(
        std::slice::from_ref(&risky),
        std::slice::from_ref(&risky.path),
        false,
    );
    assert_eq!(confirm_removal_body(&plan), RISKY_REMOVAL_NOTE);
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
fn names_the_merged_branches() {
    assert_eq!(
        branch_option_label(&["a".to_string(), "b".to_string()]),
        "Also delete the merged branches (a, b)"
    );
    assert_eq!(branch_option_label(&[]), "Also delete the merged branches");
}

#[test]
fn formats_size_age_and_the_detail_line() {
    assert_eq!(format_size(214 * 1024 * 1024, false), "214 MB");
    assert_eq!(format_size(3 * 1024 * 1024 * 1024 / 2, false), "1.5 GB");
    assert_eq!(format_size(512, false), "512 B");
    assert_eq!(format_size(5 * 1024 * 1024, true), "5.0 MB+");
    let day = 86_400_000;
    assert_eq!(format_age(0, 3 * day + 5), "3 days");
    assert_eq!(format_age(0, day), "1 day");
    assert_eq!(format_age(0, 100), "today");
    assert_eq!(format_age(0, 90 * day), "3 months");
    assert_eq!(
        candidate_detail(&candidate("C:/w/a", "preset/a1"), 3 * day),
        "214 MB · 3 days"
    );
    let mut gone = candidate("C:/w/a", "preset/a1");
    gone.missing = true;
    assert_eq!(candidate_detail(&gone, 3 * day), "folder missing");
}

#[test]
fn offers_the_cleanup_above_three_and_again_only_for_more() {
    assert!(!should_offer_cleanup(3, 0));
    assert!(should_offer_cleanup(4, 0));
    assert!(!should_offer_cleanup(4, 4));
    assert!(should_offer_cleanup(6, 4));
}

#[test]
fn gives_item_branches_a_readable_label_and_keeps_worktree_ownership() {
    let label = work_item_branch_label(19, "Fix purchase / retry: crédit");
    assert_eq!(label, "item-19-fix-purchase-retry-credit");
    let (path, branch) = preset_worktree_names("C:/repo", "abcd12", Some(&label));
    assert_eq!(path, "C:/repo-preset-abcd12");
    assert_eq!(branch, "preset/item-19-fix-purchase-retry-credit-abcd12");
    assert!(is_own_branch(&branch));
    assert!(is_own_worktree(&path));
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
