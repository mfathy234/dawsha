//! Electron-compatible JSON formatting, diagnostics, and value diff tests.

use dawsha_devtools::{diff_json, format_json, minify_json, JsonChangeKind, JsonError};
use serde_json::json;

#[test]
fn format_and_minify_keep_electron_spacing_and_unicode() {
    assert_eq!(
        format_json(r#"{"hello":"مرحبا","items":[1,{"ok":true}]}"#).expect("format"),
        "{\n  \"hello\": \"مرحبا\",\n  \"items\": [\n    1,\n    {\n      \"ok\": true\n    }\n  ]\n}"
    );
    assert_eq!(
        minify_json("{ \"a\": [1, 2] }").expect("minify"),
        "{\"a\":[1,2]}"
    );
}

#[test]
fn syntax_errors_include_the_original_side_location() {
    let error = format_json("{\n  \"a\": 1,\n  \"b\": ,\n}").expect_err("invalid input");
    assert_eq!(error.line, 3);
    assert_eq!(error.column, 8);
    assert!(!error.message.is_empty());
    assert!(matches!(
        format_json("  "),
        Err(JsonError {
            line: 1,
            column: 1,
            ..
        })
    ));
}

#[test]
fn diff_reports_changed_added_and_removed_values_in_source_order() {
    let before = json!({"id":1,"status":"Pending","total":79,"items":["Lamp","Desk mat"],"gone":true,"nested":{"x":1}});
    let after = json!({"id":1,"status":"Paid","total":84,"items":["Lamp","Desk mat","Pen"],"extra":null,"nested":{"x":2}});
    let result = diff_json(&before, &after, 100);
    assert_eq!(
        result
            .changes
            .iter()
            .map(|change| change.path.as_str())
            .collect::<Vec<_>>(),
        ["status", "total", "items[2]", "gone", "nested.x", "extra"]
    );
    assert_eq!(result.changes[0].kind, JsonChangeKind::Changed);
    assert_eq!(result.changes[2].after, Some(json!("Pen")));
    assert!(!result.truncated);
}

#[test]
fn diff_quotes_non_identifier_keys_and_caps_rows() {
    let quoted = diff_json(&json!({"a b":1}), &json!({"a b":2}), 10);
    assert_eq!(quoted.changes[0].path, "[\"a b\"]");
    let before = json!({"a":1,"b":2,"c":3});
    let after = json!({"a":2,"b":3,"c":4});
    let limited = diff_json(&before, &after, 2);
    assert_eq!(limited.changes.len(), 2);
    assert!(limited.truncated);
}
