//! The palette's matching, groups, recents and group jumps, with the Dawsha 1 tests' inputs.
use dawsha_desktop::palette::{build_groups, Group, Item};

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

#[test]
fn filters_across_groups_and_includes_search_only_items() {
    let items = items();
    let groups = build_groups(&items, "billing", &[]);
    assert_eq!(labels(&groups), ["Projects"]);
    let mut found = ids(&items, &groups[0]);
    found.sort();
    assert_eq!(found, ["p-claude", "p-codex"]);
}
