use dawsha_desktop::cost_page::parse_tags;
use dawsha_desktop::tell_early::{outlook, Outlook, TellEarly};
use serde_json::json;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

#[test]
fn a_limit_is_said_to_run_out_only_when_its_pace_passes_it_before_the_reset() {
    let now = 100 * DAY;
    let resets = Some(now + 4 * DAY);
    let fast = outlook("seven_day", 60.0, resets, now);
    assert_eq!(
        fast,
        Some(Outlook::RunsOut {
            at: now + 2 * DAY,
            early: 2 * DAY
        })
    );
    assert!(matches!(
        outlook("seven_day", 30.0, resets, now),
        Some(Outlook::Lasts { .. })
    ));
    assert_eq!(outlook("seven_day", 3.0, Some(now + 7 * DAY), now), None);
    assert_eq!(outlook("seven_day", 90.0, Some(now - HOUR), now), None);
}

#[test]
fn the_amount_is_off_until_set_and_a_damaged_value_stays_off() {
    let fresh = TellEarly::default();
    assert_eq!(fresh.watched(), None);
    for damaged in [json!("yes"), json!({ "project": true, "amountUsd": -1 })] {
        assert_eq!(TellEarly::parse(&damaged).watched(), None);
    }
    let set = TellEarly::parse(&json!({ "project": true, "amountUsd": 50 }));
    assert_eq!(set.watched(), Some(50.0));
}

#[test]
fn only_version_tags_mark_releases() {
    let listed = "v1.4.0\t200\tLoyalty card\nnightly\t150\tx\n1.3.2\t100\tArabic receipts\n";
    let tags = parse_tags(listed);
    let names: Vec<&str> = tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, ["1.4.0", "1.3.2"]);
    assert_eq!(tags[0].at, 200_000);
}
