//! The settings rule: a value that already differs from the default was chosen here and stays; anything
//! else takes the released value. Lists of things with ids gain the ids they do not have.

use serde_json::{Map, Value};

fn id(value: &Value) -> Option<&str> {
    value.get("id").and_then(Value::as_str)
}

/// Returns the merged value and adds to `kept` each path where the one here won over a different one.
pub fn merge(
    path: &str,
    current: Option<&Value>,
    default: Option<&Value>,
    incoming: &Value,
    kept: &mut Vec<String>,
) -> Value {
    let Some(current) = current else {
        return incoming.clone();
    };
    if current == incoming {
        return current.clone();
    }
    match (current, incoming) {
        (Value::Object(here), Value::Object(file)) => {
            let mut next: Map<String, Value> = here.clone();
            for (key, value) in file {
                let merged = merge(
                    &format!("{path}.{key}"),
                    here.get(key),
                    default.and_then(|d| d.get(key)),
                    value,
                    kept,
                );
                next.insert(key.clone(), merged);
            }
            Value::Object(next)
        }
        (Value::Array(here), Value::Array(file))
            if file.iter().all(|v| id(v).is_some()) && here.iter().all(|v| id(v).is_some()) =>
        {
            let mut next = here.clone();
            for value in file {
                match here.iter().find(|old| id(old) == id(value)) {
                    None => next.push(value.clone()),
                    Some(old) if old != value => kept.push(path.to_string()),
                    Some(_) => {}
                }
            }
            Value::Array(next)
        }
        _ if Some(current) == default || current.is_null() => incoming.clone(),
        _ => {
            kept.push(path.to_string());
            current.clone()
        }
    }
}
