//! Keeps one language reply small enough to hand to the editor: completion lists first, then any long list by halving.

use serde_json::{Map, Value};

/// The most completion items sent in one reply.
pub const MAX_COMPLETION_ITEMS: usize = 200;
/// The largest reply that crosses to the editor.
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;

/// A reply after capping, and whether anything was cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Capped {
    pub result: Value,
    pub truncated: bool,
}

fn size(value: &Value) -> usize {
    serde_json::to_string(value).map_or(usize::MAX, |text| text.len())
}

fn cap_completion(result: Value) -> Capped {
    if let Some(items) = result.as_array() {
        if items.len() > MAX_COMPLETION_ITEMS {
            let kept = items[..MAX_COMPLETION_ITEMS].to_vec();
            return Capped {
                result: serde_json::json!({ "isIncomplete": true, "items": kept }),
                truncated: true,
            };
        }
        return Capped {
            result,
            truncated: false,
        };
    }
    let long = result
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|items| items.len() > MAX_COMPLETION_ITEMS);
    if !long {
        return Capped {
            result,
            truncated: false,
        };
    }
    let mut list = result.as_object().cloned().unwrap_or_default();
    let kept: Vec<Value> = list
        .get("items")
        .and_then(Value::as_array)
        .map(|items| items[..MAX_COMPLETION_ITEMS].to_vec())
        .unwrap_or_default();
    list.insert("isIncomplete".to_string(), Value::Bool(true));
    list.insert("items".to_string(), Value::Array(kept));
    Capped {
        result: Value::Object(list),
        truncated: true,
    }
}

/// Caps a reply for `method` to `max_bytes`: completion lists first, then any array by halving it until it fits.
pub fn cap_reply(method: &str, result: Value, max_bytes: usize) -> Capped {
    let capped = if method == "textDocument/completion" {
        cap_completion(result)
    } else {
        Capped {
            result,
            truncated: false,
        }
    };
    if size(&capped.result) <= max_bytes {
        return capped;
    }
    let (items, as_list) = match capped.result.clone() {
        Value::Array(items) => (items, true),
        Value::Object(mut map) => match map.remove("items") {
            Some(Value::Array(items)) => (items, false),
            _ => {
                return Capped {
                    result: Value::Null,
                    truncated: true,
                }
            }
        },
        _ => {
            return Capped {
                result: Value::Null,
                truncated: true,
            }
        }
    };
    let mut count = items.len();
    let build = |count: usize| -> Value {
        if as_list {
            Value::Array(items[..count].to_vec())
        } else {
            let mut map: Map<String, Value> =
                capped.result.as_object().cloned().unwrap_or_default();
            map.insert("isIncomplete".to_string(), Value::Bool(true));
            map.insert("items".to_string(), Value::Array(items[..count].to_vec()));
            Value::Object(map)
        }
    };
    while count > 0 && size(&build(count)) > max_bytes {
        count /= 2;
    }
    Capped {
        result: build(count),
        truncated: true,
    }
}
