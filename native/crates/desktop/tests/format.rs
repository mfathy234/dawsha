use dawsha_desktop::format::{cost_text, format_tokens, format_usd, reset_text};

#[test]
fn tokens_read_like_the_usage_panel() {
    assert_eq!(format_tokens(0.0), "0");
    assert_eq!(format_tokens(999.0), "999");
    assert_eq!(format_tokens(1_500.0), "1.5K");
    assert_eq!(format_tokens(12_400.0), "12K");
    assert_eq!(format_tokens(999_400.0), "999K");
    assert_eq!(format_tokens(1_250_000.0), "1.25M");
    assert_eq!(format_tokens(12_000_000.0), "12.0M");
}

#[test]
fn money_has_two_decimals_and_a_dash_when_missing() {
    assert_eq!(format_usd(2.5), "$2.50");
    assert_eq!(cost_text(Some(0.126)), "$0.13");
    assert_eq!(cost_text(None), "–");
}

#[test]
fn reset_times_are_relative() {
    let minute = 60_000;
    let now = 1_000_000_000;
    assert_eq!(reset_text(None, now), "Reset time not reported");
    assert_eq!(reset_text(Some(now - 5), now), "Resets now");
    assert_eq!(reset_text(Some(now + 20_000), now), "Resets in 1m");
    assert_eq!(reset_text(Some(now + 40 * minute), now), "Resets in 40m");
    assert_eq!(
        reset_text(Some(now + 135 * minute), now),
        "Resets in 2h 15m"
    );
    assert_eq!(reset_text(Some(now + 120 * minute), now), "Resets in 2h");
}
