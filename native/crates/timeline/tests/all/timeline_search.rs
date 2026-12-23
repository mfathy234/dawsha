//! Ports tests/unit/timelineSearch.test.ts: searching one session's events, snippets, and the search across sessions.

use dawsha_timeline::search::{run_timeline_search, search_session_events, SEARCH_MAX_GROUPS};
use dawsha_timeline::timeline::{TimelineEvent, TimelineFilter, TimelineKind};
use std::collections::HashMap;

const MIN: i64 = 60_000;
const BASE: i64 = 1_791_453_600_000;

fn ev(minute: i64, kind: TimelineKind, text: &str) -> TimelineEvent {
    TimelineEvent::new(BASE + minute * MIN, kind, text)
}

fn session() -> Vec<TimelineEvent> {
    let mut edit = ev(2, TimelineKind::Edit, "ci/zebracache.yml");
    edit.path = Some("ci/zebracache.yml".into());
    let mut command = ev(3, TimelineKind::Command, "echo zebracache");
    command.command = Some("echo zebracache".into());
    let mut test = ev(4, TimelineKind::Test, "3 passed");
    test.command = Some("npm test".into());
    test.passed = Some(3);
    test.ok = Some(true);
    vec![
        ev(0, TimelineKind::Prompt, "Why is the zebracache step slow?"),
        ev(1, TimelineKind::Reply, "The zebracache key is missing."),
        edit,
        command,
        test,
        ev(5, TimelineKind::Error, "zebracache: cannot restore"),
    ]
}

#[test]
fn finds_prompts_replies_paths_commands_and_errors_showing_three_and_counting_all() {
    let found = search_session_events(&session(), "ZEBRACACHE", TimelineFilter::All);
    assert_eq!(found.total, 5);
    assert_eq!(
        found.hits.iter().map(|hit| hit.kind).collect::<Vec<_>>(),
        vec![
            TimelineKind::Prompt,
            TimelineKind::Reply,
            TimelineKind::Edit
        ]
    );
    assert!(found.hits[0]
        .snippet
        .iter()
        .any(|part| part.matched && part.text == "zebracache"));
}

struct Fixture {
    sessions: Vec<&'static str>,
    logs: HashMap<&'static str, Vec<TimelineEvent>>,
}

fn fixture() -> Fixture {
    let mut logs = HashMap::new();
    logs.insert("new", vec![ev(0, TimelineKind::Prompt, "nothing relevant")]);
    logs.insert("old", session());
    logs.insert(
        "older",
        vec![ev(0, TimelineKind::Prompt, "zebracache again")],
    );
    logs.insert(
        "oldest",
        vec![ev(0, TimelineKind::Prompt, "zebracache one more")],
    );
    Fixture {
        sessions: vec!["new", "old", "older", "oldest"],
        logs,
    }
}

#[test]
fn treats_an_unreadable_session_as_having_no_matches() {
    let f = fixture();
    let out = run_timeline_search(
        &f.sessions,
        |name| {
            if *name == "old" {
                None
            } else {
                f.logs.get(name).cloned()
            }
        },
        "zebracache",
        TimelineFilter::All,
        || false,
        SEARCH_MAX_GROUPS,
    );
    assert_eq!(
        out.groups.iter().map(|g| g.session).collect::<Vec<_>>(),
        vec!["older", "oldest"]
    );
}
