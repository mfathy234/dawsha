//! Maps bounded Redis command replies into grid rows.

use crate::redis_values;
use redis::Value;
use serde_json::{Map, Value as Json};

pub(super) fn reply_rows(
    args: &[Vec<u8>],
    value: Value,
    cap: usize,
) -> Result<(Vec<String>, Vec<Vec<Json>>, bool), String> {
    let command = args
        .first()
        .map(|arg| String::from_utf8_lossy(arg).to_ascii_uppercase())
        .unwrap_or_default();
    if is_hash_pairs(&command) {
        return pair_rows(value, "field", "value", cap, command == "HSCAN");
    }
    if command == "SSCAN" || command == "SCAN" {
        let column = if command == "SCAN" { "key" } else { "member" };
        return flat_rows(value, column, cap);
    }
    if command == "ZSCAN" {
        return pair_rows(value, "member", "score", cap, true);
    }
    if is_scored(&command, args) {
        return pair_rows(value, "member", "score", cap, false);
    }
    if is_stream(&command) {
        return stream_rows(value, cap);
    }
    match value {
        Value::Array(items) => {
            let truncated = items.len() > cap;
            let rows = items
                .into_iter()
                .take(cap)
                .map(|item| vec![redis_values::cell(&item)])
                .collect();
            Ok((vec!["value".into()], rows, truncated))
        }
        scalar => Ok((
            vec!["value".into()],
            vec![vec![redis_values::cell(&scalar)]],
            false,
        )),
    }
}

fn is_hash_pairs(command: &str) -> bool {
    command == "HGETALL" || command == "HSCAN"
}
fn is_stream(command: &str) -> bool {
    command == "XRANGE" || command == "XREVRANGE"
}
fn is_scored(command: &str, args: &[Vec<u8>]) -> bool {
    ["ZRANGE", "ZREVRANGE", "ZRANGEBYSCORE", "ZREVRANGEBYSCORE"].contains(&command)
        && args
            .iter()
            .any(|arg| arg.eq_ignore_ascii_case(b"WITHSCORES"))
}
pub(super) fn array(value: Value) -> Vec<Value> {
    match value {
        Value::Array(values) => values,
        _ => Vec::new(),
    }
}

fn cursor_rows(value: Value) -> (Vec<Value>, bool) {
    let mut outer = array(value);
    if outer.len() == 2 {
        let cursor = outer.first().map(redis_values::string).unwrap_or_default();
        if matches!(outer.get(1), Some(Value::Array(_))) {
            return (array(outer.pop().unwrap_or(Value::Nil)), cursor != "0");
        }
    }
    (outer, false)
}

fn flat_rows(
    value: Value,
    column: &str,
    cap: usize,
) -> Result<(Vec<String>, Vec<Vec<Json>>, bool), String> {
    let (values, cursor_more) = cursor_rows(value);
    let truncated = cursor_more || values.len() > cap;
    let rows = values
        .into_iter()
        .take(cap)
        .map(|item| vec![redis_values::cell(&item)])
        .collect();
    Ok((vec![column.into()], rows, truncated))
}

fn pair_rows(
    value: Value,
    left: &str,
    right: &str,
    cap: usize,
    cursor_reply: bool,
) -> Result<(Vec<String>, Vec<Vec<Json>>, bool), String> {
    let (values, cursor_more) = if cursor_reply {
        cursor_rows(value)
    } else {
        (array(value), false)
    };
    let total = values.len().saturating_add(1) / 2;
    let rows = values
        .chunks(2)
        .take(cap)
        .filter_map(|pair| {
            let first = pair.first().map(redis_values::cell)?;
            let second = pair.get(1).map(redis_values::cell)?;
            let second = if right == "score" {
                second
                    .as_str()
                    .and_then(|text| text.parse::<f64>().ok())
                    .map(Json::from)
                    .unwrap_or(second)
            } else {
                second
            };
            Some(vec![first, second])
        })
        .collect();
    Ok((
        vec![left.into(), right.into()],
        rows,
        cursor_more || total > cap,
    ))
}

fn stream_rows(value: Value, cap: usize) -> Result<(Vec<String>, Vec<Vec<Json>>, bool), String> {
    let entries = array(value);
    let mut fields = Vec::new();
    let mut decoded = Vec::new();
    for entry in entries.iter().take(cap) {
        let parts = array(entry.clone());
        if parts.len() < 2 {
            continue;
        }
        let id = redis_values::cell(&parts[0]);
        let pairs = array(parts[1].clone());
        let mut object = Map::new();
        for pair in pairs.chunks(2) {
            if let (Some(name), Some(value)) = (pair.first(), pair.get(1)) {
                let name = redis_values::string(name);
                if !fields.contains(&name) {
                    fields.push(name.clone());
                }
                object.insert(name, redis_values::cell(value));
            }
        }
        decoded.push((id, object));
    }
    let overflow = fields.len() > 30;
    let columns = if overflow {
        vec!["id".into(), "fields".into()]
    } else {
        std::iter::once("id".into())
            .chain(fields.iter().cloned())
            .collect()
    };
    let rows = decoded
        .into_iter()
        .map(|(id, object)| {
            if overflow {
                return vec![id, Json::Object(object)];
            }
            let mut row = vec![id];
            row.extend(
                fields
                    .iter()
                    .map(|name| object.get(name).cloned().unwrap_or(Json::Null)),
            );
            row
        })
        .collect();
    Ok((columns, rows, entries.len() > cap))
}
