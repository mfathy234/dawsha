//! Direct tests for debugger permission explanations and UI value limits.

use dawsha_debug::model::VALUE_BYTES;
use dawsha_debug::permission::explain_debug_error_for;
use dawsha_debug::values::cap_value;

#[test]
fn permission_errors_are_mapped_by_platform_and_case_insensitively() {
    assert!(explain_debug_error_for("EPERM: ptrace denied", "darwin").contains("Developer Tools"));
    assert!(
        explain_debug_error_for("Could not attach to process", "linux").contains("ptrace_scope")
    );
    assert!(explain_debug_error_for("failed to attach", "win32").contains("Windows"));
    assert_eq!(
        explain_debug_error_for("adapter disconnected", "linux"),
        "adapter disconnected"
    );
}

#[test]
fn value_cap_preserves_short_and_empty_values() {
    assert_eq!(cap_value("").value, "");
    assert!(!cap_value("").truncated);
    let value = "ready";
    assert_eq!(cap_value(value).value, value);
    assert!(!cap_value(value).truncated);
}

#[test]
fn value_cap_ends_on_a_character_boundary() {
    let value = format!("a{}", "ش".repeat(VALUE_BYTES / 2));
    let capped = cap_value(&value);
    assert_eq!(capped.value.len(), VALUE_BYTES - 1);
    assert!(capped.truncated);
    assert!(capped.value.starts_with('a'));
    assert!(capped
        .value
        .chars()
        .skip(1)
        .all(|character| character == 'ش'));
}
