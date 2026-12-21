use dawsha_lsp::limits::{cap_reply, MAX_COMPLETION_ITEMS, MAX_MESSAGE_BYTES};
use serde_json::{json, Value};

fn items(count: usize) -> Vec<Value> {
    (0..count)
        .map(|index| json!({ "label": format!("item {index}") }))
        .collect()
}

#[test]
fn a_small_reply_passes_through_untouched() {
    let capped = cap_reply(
        "textDocument/hover",
        json!({ "contents": "x" }),
        MAX_MESSAGE_BYTES,
    );
    assert_eq!(capped.result, json!({ "contents": "x" }));
    assert!(!capped.truncated);
}

#[test]
fn a_long_completion_array_keeps_the_first_items_and_marks_incomplete() {
    let capped = cap_reply(
        "textDocument/completion",
        json!(items(250)),
        MAX_MESSAGE_BYTES,
    );
    assert!(capped.truncated);
    assert_eq!(capped.result["isIncomplete"], json!(true));
    assert_eq!(
        capped.result["items"].as_array().map(Vec::len),
        Some(MAX_COMPLETION_ITEMS)
    );
}

#[test]
fn a_completion_list_object_is_capped_and_keeps_its_other_fields() {
    let list = json!({ "isIncomplete": false, "items": items(230) });
    let capped = cap_reply("textDocument/completion", list, MAX_MESSAGE_BYTES);
    assert!(capped.truncated);
    assert_eq!(
        capped.result["items"].as_array().map(Vec::len),
        Some(MAX_COMPLETION_ITEMS)
    );
    assert_eq!(capped.result["isIncomplete"], json!(true));
}

#[test]
fn an_oversized_array_is_halved_until_it_fits() {
    let big = json!(items(20_000));
    let capped = cap_reply("textDocument/references", big, 4096);
    assert!(capped.truncated);
    let kept = capped.result.as_array().map(Vec::len).unwrap_or(0);
    assert!(kept > 0 && kept < 20_000);
    assert!(
        serde_json::to_string(&capped.result)
            .map(|text| text.len())
            .unwrap_or(usize::MAX)
            <= 4096
    );
}

#[test]
fn an_oversized_object_without_items_is_replaced_by_null() {
    let capped = cap_reply(
        "textDocument/hover",
        json!({ "text": "x".repeat(10_000) }),
        1024,
    );
    assert_eq!(capped.result, Value::Null);
    assert!(capped.truncated);
}
