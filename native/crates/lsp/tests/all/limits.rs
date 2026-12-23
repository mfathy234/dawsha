use dawsha_lsp::limits::{cap_reply, MAX_COMPLETION_ITEMS, MAX_MESSAGE_BYTES};
use serde_json::{json, Value};

fn items(count: usize) -> Vec<Value> {
    (0..count)
        .map(|index| json!({ "label": format!("item {index}") }))
        .collect()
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
