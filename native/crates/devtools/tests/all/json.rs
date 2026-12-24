//! Dawsha 1 compatible JSON formatting, diagnostics, and value diff tests.

use dawsha_devtools::{format_json, minify_json};

#[test]
fn format_and_minify_keep_dawsha_1_spacing_and_unicode() {
    assert_eq!(
        format_json(r#"{"hello":"مرحبا","items":[1,{"ok":true}]}"#).expect("format"),
        "{\n  \"hello\": \"مرحبا\",\n  \"items\": [\n    1,\n    {\n      \"ok\": true\n    }\n  ]\n}"
    );
    assert_eq!(
        minify_json("{ \"a\": [1, 2] }").expect("minify"),
        "{\"a\":[1,2]}"
    );
}
