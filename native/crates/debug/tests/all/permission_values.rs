//! Direct tests for debugger permission explanations and UI value limits.

use dawsha_debug::model::VALUE_BYTES;
use dawsha_debug::values::cap_value;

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
