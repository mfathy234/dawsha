//! The palette's matching, groups, recents and group jumps, with the Electron tests' inputs.
use dawsha_desktop::palette::{
    build_groups, fuzzy_match, jump_group, move_selection, push_recent, Group, Item,
};

fn item(id: &str, title: &str, group: &str) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        group: group.into(),
        ..Item::default()
    }
}

fn items() -> Vec<Item> {
    let mut compare = item("a-compare", "Ask two agents", "Actions");
    compare.keywords = Some("compare".into());
    let mut codex = item("p-codex", "Start Codex in billing-api", "Projects");
    codex.search_only = true;
    vec![
        item("s1", "1 - Add dark mode toggle", "Sessions"),
        item("s2", "2 - Refactor invoice totals", "Sessions"),
        item("a-new", "New session", "Actions"),
        item("a-resume", "Resume a session", "Actions"),
        compare,
        item("p-claude", "Start Claude in billing-api", "Projects"),
        codex,
        item("l1", "Open \"Morning\"", "Layouts"),
    ]
}

fn labels(groups: &[Group]) -> Vec<&str> {
    groups.iter().map(|g| g.label.as_str()).collect()
}

fn ids(items: &[Item], group: &Group) -> Vec<String> {
    group
        .rows
        .iter()
        .map(|r| items[r.index].id.clone())
        .collect()
}

fn all_ids(items: &[Item], groups: &[Group]) -> Vec<String> {
    groups.iter().flat_map(|g| ids(items, g)).collect()
}

#[test]
fn matches_everything_for_an_empty_query() {
    let found = fuzzy_match("  ", "anything").expect("match");
    assert_eq!(found.score, 0.0);
    assert!(found.indexes.is_empty());
}

#[test]
fn prefers_substrings_at_a_word_start_over_scattered_letters() {
    let word = fuzzy_match("res", "Resume a session").expect("word");
    let scattered = fuzzy_match("res", "Open the recent sessions").expect("scattered");
    assert_eq!(word.indexes, vec![0, 1, 2]);
    assert!(word.score > scattered.score);
}

#[test]
fn requires_every_word_of_the_query() {
    assert!(fuzzy_match("start billing", "Start Claude in billing-api").is_some());
    assert!(fuzzy_match("start docs", "Start Claude in billing-api").is_none());
}

#[test]
fn falls_back_to_a_subsequence_and_reports_the_letters() {
    assert_eq!(
        fuzzy_match("nse", "New session").expect("match").indexes,
        vec![0, 4, 5]
    );
    assert!(fuzzy_match("zzz", "New session").is_none());
    assert!(fuzzy_match("CLAUDE", "Start claude").is_some());
}

#[test]
fn counts_characters_in_arabic_titles() {
    assert_eq!(
        fuzzy_match("جلسة", "فتح جلسة").expect("arabic").indexes,
        vec![4, 5, 6, 7]
    );
}

#[test]
fn lists_groups_in_order_and_hides_search_only_items() {
    let items = items();
    let groups = build_groups(&items, "", &[]);
    assert_eq!(
        labels(&groups),
        ["Sessions", "Actions", "Projects", "Layouts"]
    );
    assert!(!all_ids(&items, &groups).contains(&"p-codex".to_string()));
}

#[test]
fn puts_recent_commands_first_and_removes_them_from_their_group() {
    let items = items();
    let recents = ["a-resume", "gone", "s2"].map(String::from);
    let groups = build_groups(&items, "", &recents);
    assert_eq!(groups[0].label, "Recent");
    assert_eq!(ids(&items, &groups[0]), ["a-resume", "s2"]);
    let actions = groups
        .iter()
        .find(|g| g.label == "Actions")
        .expect("actions");
    assert_eq!(ids(&items, actions), ["a-new", "a-compare"]);
}

#[test]
fn filters_across_groups_and_includes_search_only_items() {
    let items = items();
    let groups = build_groups(&items, "billing", &[]);
    assert_eq!(labels(&groups), ["Projects"]);
    let mut found = ids(&items, &groups[0]);
    found.sort();
    assert_eq!(found, ["p-claude", "p-codex"]);
}

#[test]
fn matches_keywords_and_ranks_the_better_title_match_first() {
    let items = items();
    assert_eq!(
        all_ids(&items, &build_groups(&items, "compare", &[])),
        ["a-compare"]
    );
    let ranked = build_groups(&items, "session", &[]);
    let actions = ranked
        .iter()
        .find(|g| g.label == "Actions")
        .expect("actions");
    assert_eq!(ids(&items, actions), ["a-new", "a-resume"]);
}

#[test]
fn needs_keywords_to_hold_each_word() {
    let mut handoff = item("h", "Continue in Codex", "Actions");
    handoff.keywords = Some("handoff switch agent summary".into());
    let items = vec![handoff];
    assert!(build_groups(&items, "docs day", &[]).is_empty());
    assert_eq!(build_groups(&items, "switch agent", &[]).len(), 1);
    assert_eq!(build_groups(&items, "SUMMARY", &[]).len(), 1);
}

#[test]
fn returns_the_highlighted_indexes_of_a_title_match() {
    let items = items();
    let groups = build_groups(&items, "two", &[]);
    assert_eq!(groups[0].rows[0].indexes, vec![4, 5, 6]);
}

#[test]
fn jumps_between_groups_and_wraps() {
    let items = items();
    let groups = build_groups(&items, "", &[]);
    let last = all_ids(&items, &groups).len() - 1;
    assert_eq!(jump_group(&groups, 0, true), 2);
    assert_eq!(jump_group(&groups, 3, true), 5);
    assert_eq!(jump_group(&groups, last, true), 0);
    assert_eq!(jump_group(&groups, 3, false), 2);
    assert_eq!(jump_group(&groups, 2, false), 0);
    assert_eq!(jump_group(&groups, 0, false), last);
    assert_eq!(jump_group(&[], 0, true), 0);
}

#[test]
fn keeps_recents_without_duplicates_and_capped() {
    let base = ["a", "b", "c"].map(String::from);
    assert_eq!(push_recent(&base, "c", 12), ["c", "a", "b"]);
    assert_eq!(push_recent(&base[..2], "z", 2), ["z", "a"]);
}

#[test]
fn moves_the_selection_and_wraps() {
    assert_eq!(move_selection(0, -1, 3), 2);
    assert_eq!(move_selection(2, 1, 3), 0);
    assert_eq!(move_selection(0, 1, 0), 0);
}
