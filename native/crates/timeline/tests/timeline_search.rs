//! Ports tests/unit/timelineSearch.test.ts: searching one session's events, snippets, and the search across sessions.

use dawsha_timeline::search::{
    matched_field, run_timeline_search, search_session_events, snippet_parts, SEARCH_MAX_GROUPS,
};
use dawsha_timeline::timeline::{TextPart, TimelineEvent, TimelineFilter, TimelineKind};
use std::cell::Cell;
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

#[test]
fn narrows_to_the_chosen_kind() {
    let kinds = |filter, query: &str| search_session_events(&session(), query, filter);
    assert_eq!(
        kinds(TimelineFilter::Edits, "zebracache")
            .hits
            .iter()
            .map(|h| h.kind)
            .collect::<Vec<_>>(),
        vec![TimelineKind::Edit]
    );
    assert_eq!(kinds(TimelineFilter::Commands, "zebracache").total, 1);
    assert_eq!(kinds(TimelineFilter::Tests, "3 passed").total, 1);
    assert_eq!(kinds(TimelineFilter::Tests, "zebracache").total, 0);
}

#[test]
fn has_no_hits_for_an_empty_or_unknown_query() {
    assert_eq!(
        search_session_events(&session(), "  ", TimelineFilter::All).total,
        0
    );
    assert_eq!(
        search_session_events(&session(), "nothing here", TimelineFilter::All).total,
        0
    );
}

#[test]
fn cuts_a_window_around_the_first_match_with_ellipses_and_marks_every_match() {
    let text = format!("{}needle and needle {}", "a ".repeat(60), "b ".repeat(60));
    let parts = snippet_parts(&text, "needle", 20);
    let joined: String = parts.iter().map(|part| part.text.as_str()).collect();
    assert!(joined.starts_with('…'));
    assert!(joined.ends_with('…'));
    assert_eq!(parts.iter().filter(|part| part.matched).count(), 2);
}

#[test]
fn shows_the_start_of_text_that_does_not_contain_the_query() {
    assert_eq!(
        snippet_parts("short text", "zzz", 48),
        vec![TextPart {
            text: "short text".into(),
            matched: false
        }]
    );
}

#[test]
fn names_the_field_that_matched() {
    let mut event = ev(0, TimelineKind::Read, "Read 2 files");
    event.paths = Some(vec!["src/a.ts".into(), "src/needle.ts".into()]);
    assert_eq!(matched_field(&event, "needle"), "src/needle.ts");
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
fn groups_matches_by_session_in_the_order_given_and_skips_sessions_without_any() {
    let f = fixture();
    let out = run_timeline_search(
        &f.sessions,
        |name| f.logs.get(name).cloned(),
        "zebracache",
        TimelineFilter::All,
        || false,
        SEARCH_MAX_GROUPS,
    );
    assert_eq!(
        out.groups.iter().map(|g| g.session).collect::<Vec<_>>(),
        vec!["old", "older", "oldest"]
    );
    assert_eq!(out.groups[0].total, 5);
    assert_eq!(out.scanned, 4);
    assert!(!out.more);
}

#[test]
fn stops_at_the_group_limit_and_says_there_is_more() {
    let f = fixture();
    let out = run_timeline_search(
        &f.sessions,
        |name| f.logs.get(name).cloned(),
        "zebracache",
        TimelineFilter::All,
        || false,
        2,
    );
    assert_eq!(out.groups.len(), 2);
    assert!(out.more);
    assert_eq!(out.scanned, 3);
}

#[test]
fn stops_reading_as_soon_as_it_is_cancelled() {
    let f = fixture();
    let loads = Cell::new(0);
    let cancelled = Cell::new(false);
    let out = run_timeline_search(
        &f.sessions,
        |name| {
            loads.set(loads.get() + 1);
            if loads.get() == 2 {
                cancelled.set(true);
            }
            f.logs.get(name).cloned()
        },
        "zebracache",
        TimelineFilter::All,
        || cancelled.get(),
        SEARCH_MAX_GROUPS,
    );
    assert!(out.cancelled);
    assert_eq!(loads.get(), 2);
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

#[test]
fn does_nothing_for_an_empty_query() {
    let f = fixture();
    let out = run_timeline_search(
        &f.sessions,
        |name| f.logs.get(name).cloned(),
        " ",
        TimelineFilter::All,
        || false,
        SEARCH_MAX_GROUPS,
    );
    assert!(out.groups.is_empty());
    assert_eq!((out.scanned, out.more, out.cancelled), (0, false, false));
}
