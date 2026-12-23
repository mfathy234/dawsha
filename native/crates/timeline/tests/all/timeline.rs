//! Ports tests/unit/timeline.test.ts (the parts ported so far): merging, filtering, search helpers, and labels.

use dawsha_timeline::timeline::{highlight_parts, merge_timeline, TimelineEvent, TimelineKind};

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
fn highlights_arabic_text_without_splitting_characters() {
    let parts = highlight_parts("إعادة المحاولة", "المحاولة");
    assert_eq!(
        parts.last().map(|p| (p.text.as_str(), p.matched)),
        Some(("المحاولة", true))
    );
}
