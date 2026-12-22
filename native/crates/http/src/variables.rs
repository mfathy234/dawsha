//! Resolves placeholders without changing unknown variables.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

static DYNAMIC_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Replaces `{{ key }}` from the supplied values and leaves missing names intact.
pub fn replace_variables(input: &str, values: &[(&str, &str)]) -> String {
    let mut output = input.to_owned();
    for _ in 0..10 {
        let mut next = String::new();
        let mut rest = output.as_str();
        while let Some(start) = rest.find("{{") {
            next.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                next.push_str(&rest[start..]);
                rest = "";
                break;
            };
            let key = after[..end].trim();
            if let Some((_, value)) = values.iter().find(|(candidate, _)| *candidate == key) {
                next.push_str(value);
            } else if let Some(value) = dynamic_value(key) {
                next.push_str(&value);
            } else {
                next.push_str(&rest[start..start + 2 + end + 2]);
            }
            rest = &after[end + 2..];
        }
        next.push_str(rest);
        if next == output {
            break;
        }
        output = next;
    }
    output
}

pub(crate) fn dynamic_value(name: &str) -> Option<String> {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis();
    let sequence = DYNAMIC_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    match name {
        "$guid" => Some(format!("{millis:012x}-0000-4000-8000-{sequence:012x}")),
        "$timestamp" => Some((millis / 1000).to_string()),
        "$isoTimestamp" => Some(format!("{}Z", iso_utc(millis / 1000))),
        "$randomInt" => Some((sequence % 1000).to_string()),
        _ => None,
    }
}

fn iso_utc(seconds: u128) -> String {
    let days = seconds / 86_400;
    let day_seconds = seconds % 86_400;
    let z = i128::try_from(days).unwrap_or(i128::MAX) + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        day_seconds / 3600,
        day_seconds / 60 % 60,
        day_seconds % 60
    )
}

/// Describes named variables using environment, collection, globals, then built-in precedence.
pub fn describe_variables(
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    names: &[String],
) -> Vec<Value> {
    let mut unique: Vec<&str> = Vec::new();
    for name in names {
        if !unique.contains(&name.as_str()) {
            unique.push(name.as_str());
        }
    }
    unique
        .into_iter()
        .map(|name| {
            let environment = workspace
                .get("environments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|item| item.get("id").and_then(Value::as_str) == environment_id);
            let collection = workspace
                .get("collections")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|item| item.get("id").and_then(Value::as_str) == collection_id);
            if let Some(variable) =
                environment.and_then(|item| find_env(item.get("variables"), name))
            {
                return info(
                    name,
                    "environment",
                    env_value(variable),
                    variable.get("type").and_then(Value::as_str) == Some("secret"),
                );
            }
            if let Some(variable) =
                collection.and_then(|item| find_variable(item.get("variables"), name))
            {
                return info(
                    name,
                    "collection",
                    variable.get("value").and_then(Value::as_str),
                    sensitive_name(name),
                );
            }
            if let Some(variable) = find_env(workspace.get("globals"), name) {
                return info(
                    name,
                    "globals",
                    env_value(variable),
                    variable.get("type").and_then(Value::as_str) == Some("secret"),
                );
            }
            let source = if ["$guid", "$timestamp", "$isoTimestamp", "$randomInt"].contains(&name) {
                "built-in"
            } else {
                "unset"
            };
            info(name, source, None, false)
        })
        .collect()
}

/// Resolves the effective value for one variable using Electron scope precedence.
pub fn resolve_variable(
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    name: &str,
) -> Option<String> {
    let environment = workspace
        .get("environments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item.get("id").and_then(Value::as_str) == environment_id);
    if let Some(value) = environment
        .and_then(|item| find_env(item.get("variables"), name))
        .and_then(env_value)
    {
        return Some(value.to_owned());
    }
    let collection = workspace
        .get("collections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item.get("id").and_then(Value::as_str) == collection_id);
    if let Some(value) = collection
        .and_then(|item| find_variable(item.get("variables"), name))
        .and_then(|row| row.get("value").and_then(Value::as_str))
    {
        return Some(value.to_owned());
    }
    find_env(workspace.get("globals"), name)
        .and_then(env_value)
        .map(str::to_owned)
}

fn info(name: &str, source: &str, value: Option<&str>, secret: bool) -> Value {
    json!({"name":name,"value":if secret { None } else { value },"secret":secret,"source":source})
}
fn find_env<'a>(rows: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    find_variable(rows, name)
        .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
}
fn find_variable<'a>(rows: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    rows?.as_array()?.iter().find(|row| {
        row.get("key").and_then(Value::as_str) == Some(name)
            && row.get("enabled").and_then(Value::as_bool) != Some(false)
    })
}
fn env_value(row: &Value) -> Option<&str> {
    row.get("currentValue")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| row.get("sharedValue").and_then(Value::as_str))
}
fn sensitive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "api_key",
        "api-key",
        "authorization",
        "cookie",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
        && !lower.contains("expires")
        && !lower.contains("token_type")
}
