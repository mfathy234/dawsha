//! Ports tests/unit/timeline.test.ts (the parts ported so far): merging, filtering, search helpers, and labels.

use dawsha_timeline::timeline::{
    basename, filter_events, format_span, highlight_parts, merge_timeline, read_text,
    relative_path, search_events, step_match, TextPart, TimelineEvent, TimelineFilter,
    TimelineKind,
};

const MIN: i64 = 60_000;
const BASE: i64 = 1_791_453_600_000;

fn ev(minute: f64, kind: TimelineKind, text: &str) -> TimelineEvent {
    TimelineEvent::new(BASE + (minute * MIN as f64) as i64, kind, text)
}

fn with_paths(mut event: TimelineEvent, paths: &[&str]) -> TimelineEvent {
    event.paths = Some(paths.iter().map(|p| p.to_string()).collect());
    event
}

fn with_path(mut event: TimelineEvent, path: &str) -> TimelineEvent {
    event.path = Some(path.into());
    event
}

fn with_command(mut event: TimelineEvent, command: &str) -> TimelineEvent {
    event.command = Some(command.into());
    event
}

fn with_counts(mut event: TimelineEvent, added: u64, removed: u64) -> TimelineEvent {
    event.added = Some(added);
    event.removed = Some(removed);
    event
}

fn sample() -> Vec<TimelineEvent> {
    let log = vec![
        ev(0.0, TimelineKind::Prompt, "Add retry to the webhook sender"),
        with_paths(ev(1.0, TimelineKind::Read, "Read a.ts"), &["src/a.ts"]),
        with_paths(ev(2.0, TimelineKind::Read, "Read b.ts"), &["src/b.ts"]),
        with_counts(
            with_path(
                ev(5.0, TimelineKind::Edit, "src/sender.ts"),
                "src/sender.ts",
            ),
            3,
            1,
        ),
        with_counts(
            with_path(
                ev(6.0, TimelineKind::Edit, "src/sender.ts"),
                "src/sender.ts",
            ),
            1,
            0,
        ),
        with_counts(
            with_path(ev(7.0, TimelineKind::Edit, "src/other.ts"), "src/other.ts"),
            2,
            0,
        ),
        with_command(
            ev(8.0, TimelineKind::Test, "23 passed · 1 failed"),
            "npm test",
        ),
        with_command(ev(9.0, TimelineKind::Command, "git status"), "git status"),
        with_command(ev(12.0, TimelineKind::Test, "24 passed"), "npm test"),
    ];
    let mut approval = ev(5.0, TimelineKind::Approval, "npm test");
    approval.allowed = Some(true);
    let mut all = log;
    all.push(approval);
    merge_timeline(&all, &[])
}

fn kinds(events: &[TimelineEvent]) -> Vec<TimelineKind> {
    events.iter().map(|event| event.kind).collect()
}

#[test]
fn orders_by_time_and_folds_neighbouring_reads_into_one() {
    let merged = sample();
    assert!(merged.windows(2).all(|pair| pair[0].at <= pair[1].at));
    let reads: Vec<&TimelineEvent> = merged
        .iter()
        .filter(|e| e.is_kind(TimelineKind::Read))
        .collect();
    assert_eq!(reads.len(), 1);
    assert_eq!(
        reads[0].paths,
        Some(vec!["src/a.ts".to_string(), "src/b.ts".to_string()])
    );
    assert_eq!(reads[0].text, "Read 2 files");
}

#[test]
fn keeps_only_the_chosen_kinds() {
    let merged = sample();
    assert_eq!(
        kinds(&filter_events(&merged, TimelineFilter::Prompts)),
        vec![TimelineKind::Prompt]
    );
    assert_eq!(filter_events(&merged, TimelineFilter::Edits).len(), 3);
    assert_eq!(filter_events(&merged, TimelineFilter::Tests).len(), 2);
    assert_eq!(
        kinds(&filter_events(&merged, TimelineFilter::Commands)),
        vec![
            TimelineKind::Test,
            TimelineKind::Command,
            TimelineKind::Test
        ]
    );
    assert_eq!(filter_events(&merged, TimelineFilter::Approvals).len(), 1);
    assert_eq!(
        filter_events(&merged, TimelineFilter::All).len(),
        merged.len()
    );
}

#[test]
fn matches_prompt_text_paths_and_commands_case_insensitively() {
    let merged = sample();
    let kinds_found = |query: &str| -> Vec<TimelineKind> {
        search_events(&merged, query)
            .into_iter()
            .map(|i| merged[i].kind)
            .collect()
    };
    assert_eq!(kinds_found("WEBHOOK"), vec![TimelineKind::Prompt]);
    assert_eq!(
        kinds_found("sender.ts"),
        vec![TimelineKind::Edit, TimelineKind::Edit]
    );
    assert_eq!(kinds_found("git status"), vec![TimelineKind::Command]);
    assert_eq!(
        kinds_found("npm test"),
        vec![
            TimelineKind::Approval,
            TimelineKind::Test,
            TimelineKind::Test
        ]
    );
    assert!(search_events(&merged, "   ").is_empty());
    assert!(search_events(&merged, "zzz").is_empty());
}

#[test]
fn splits_text_around_every_match_for_highlighting() {
    let part = |text: &str, matched: bool| TextPart {
        text: text.into(),
        matched,
    };
    assert_eq!(
        highlight_parts("Retry the retry", "retry"),
        vec![
            part("Retry", true),
            part(" the ", false),
            part("retry", true)
        ]
    );
    assert_eq!(highlight_parts("plain", ""), vec![part("plain", false)]);
}

#[test]
fn highlights_arabic_text_without_splitting_characters() {
    let parts = highlight_parts("إعادة المحاولة", "المحاولة");
    assert_eq!(
        parts.last().map(|p| (p.text.as_str(), p.matched)),
        Some(("المحاولة", true))
    );
}

#[test]
fn steps_through_matches_and_wraps_around() {
    assert_eq!(step_match(3, 0, true), Some(1));
    assert_eq!(step_match(3, 2, true), Some(0));
    assert_eq!(step_match(3, 0, false), Some(2));
    assert_eq!(step_match(3, -1, false), Some(2));
    assert_eq!(step_match(0, -1, true), None);
}

#[test]
fn makes_paths_relative_to_the_folder() {
    assert_eq!(
        relative_path("C:\\Work\\app\\src\\a.ts", "c:/work/app"),
        "src/a.ts"
    );
    assert_eq!(
        relative_path("/home/me/app/src/a.ts", "/home/me/app/"),
        "src/a.ts"
    );
    assert_eq!(
        relative_path("/elsewhere/a.ts", "/home/me/app"),
        "/elsewhere/a.ts"
    );
}

#[test]
fn formats_spans() {
    assert_eq!(format_span(0), "0m");
    assert_eq!(format_span(30_000), "30s");
    assert_eq!(format_span(41 * MIN), "41m");
    assert_eq!(format_span(135 * MIN), "2h 15m");
}

#[test]
fn names_read_labels_and_base_names_for_windows_and_posix_paths() {
    assert_eq!(
        read_text(&["src/a.ts".into(), "src/a.ts".into()]),
        "Read a.ts"
    );
    assert_eq!(
        read_text(&["src/a.ts".into(), "src/b.ts".into()]),
        "Read 2 files"
    );
    assert_eq!(read_text(&[]), "Read 1 files");
    assert_eq!(basename("C:\\Work\\app\\"), "app");
    assert_eq!(basename("/home/me/a.ts"), "a.ts");
    assert_eq!(basename(""), "");
}

#[test]
fn merges_log_and_local_events_by_time_with_the_log_first_on_ties() {
    let log = vec![ev(1.0, TimelineKind::Prompt, "from log")];
    let local = vec![ev(1.0, TimelineKind::Approval, "from app")];
    let merged = merge_timeline(&log, &local);
    assert_eq!(
        merged.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
        vec!["from log", "from app"]
    );
    assert_eq!(
        merged.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        vec!["0", "1"]
    );
}
