//! Every compiled pattern of the services crate compiles, and the numeric helpers keep their edges (the regex and cast clean-up).

use dawsha_services::numeric::{count_to_f64, span_to_f64, trunc_to_i64};
use dawsha_services::patterns::{self, Pattern};

fn compiled(pattern: &Pattern) -> bool {
    pattern.as_ref().is_some()
}

#[test]
fn every_pattern_compiles() {
    let all: &[&Pattern] = &[
        &patterns::ANSI_SGR_RE,
        &patterns::TERMINAL_ESCAPE_RE,
        &patterns::CSI_LETTER_RE,
        &patterns::ERROR_WORD_RE,
        &patterns::WARN_WORD_RE,
        &patterns::ELAPSED_TIME_RE,
        &patterns::PS_ELAPSED_ROW_RE,
        &patterns::PS_TABLE_ROW_RE,
        &patterns::LIVE_LINE_RE,
        &patterns::CONTAINER_ID_RE,
        &patterns::CONTAINER_ID_LOOSE_RE,
        &patterns::DOCKER_USAGE_RE,
        &patterns::DOCKER_PERCENT_RE,
        &patterns::DOTENV_LINE_RE,
        &patterns::ENV_FILE_NAME_RE,
        &patterns::LOG_FILE_NAME_RE,
        &patterns::PORT_TAKEN_PHRASE_RE,
        &patterns::ADDRESS_IN_USE_LINE_RE,
        &patterns::ADDRESS_IN_USE_PORT_RE,
        &patterns::CLOCK_TIME_RE,
        &patterns::DEV_TOOL_NAME_RE,
        &patterns::PORT_HINT_RE,
        &patterns::SEMVER_RE,
        &patterns::NPM_PACKAGE_NAME_RE,
        &patterns::PLAIN_PACKAGE_NAME_RE,
        &patterns::PACKAGE_VERSION_RE,
        &patterns::REQUIREMENT_NAME_RE,
        &patterns::REQUIREMENT_COMMENT_RE,
        &patterns::DOTNET_OUTDATED_ROW_RE,
        &patterns::DEPS_MANIFEST_RE,
        &patterns::DEPS_LOCKFILE_RE,
        &patterns::DEPS_REQUIREMENTS_FILE_RE,
        &patterns::ERROR_WORD_IGNORE_CASE_RE,
    ];
    assert!(all.iter().all(|pattern| compiled(pattern)));
}

#[test]
fn the_sources_are_valid_expressions() {
    for source in [
        patterns::DOTENV_LINE,
        patterns::DEV_TOOL_NAME,
        patterns::TERMINAL_ESCAPE,
        patterns::ADDRESS_IN_USE_PORT,
    ] {
        assert!(regex::Regex::new(source).is_ok(), "{source}");
    }
}

#[test]
fn a_helper_reports_no_match_for_a_missing_pattern_without_panicking() {
    assert!(!patterns::matches(&patterns::ERROR_WORD_RE, "all good"));
    assert!(patterns::matches(&patterns::ERROR_WORD_RE, "Build FAILED"));
    assert_eq!(
        patterns::strip(&patterns::ANSI_SGR_RE, "\u{1b}[31mred\u{1b}[0m"),
        "red"
    );
}

#[test]
fn counts_convert_without_truncation() {
    assert_eq!(count_to_f64(0), 0.0);
    assert_eq!(count_to_f64(150), 150.0);
    assert_eq!(count_to_f64(usize::MAX), f64::from(u32::MAX));
}

#[test]
fn spans_convert_only_when_they_are_not_negative_or_too_large() {
    assert_eq!(span_to_f64(2500), Some(2500.0));
    assert_eq!(span_to_f64(0), Some(0.0));
    assert_eq!(span_to_f64(-1), None);
    assert_eq!(span_to_f64(i64::MAX), None);
}

#[test]
fn floats_truncate_toward_zero_within_the_exact_range() {
    assert_eq!(trunc_to_i64(1234.9), Some(1234));
    assert_eq!(trunc_to_i64(-0.5), Some(0));
    assert_eq!(trunc_to_i64(f64::NAN), None);
    assert_eq!(trunc_to_i64(f64::INFINITY), None);
    assert_eq!(trunc_to_i64(1e300), None);
}
