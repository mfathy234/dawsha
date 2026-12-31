//! Redis edit checks and command previews.
use crate::edit_apply::Change;
use crate::redis_edit::RedisKind;
use crate::types::DbCell;
use std::collections::BTreeMap;

pub(super) fn problem(
    kind: &RedisKind,
    rows: &crate::edit_model::Rows,
    changes: &[(usize, Change)],
) -> Option<(usize, String)> {
    let (column, label, required): (Option<&str>, Option<&str>, &[&str]) = match kind {
        RedisKind::Hash => (Some("field"), Some("field"), &["field", "value"]),
        RedisKind::List => (None, None, &["value"]),
        RedisKind::Set => (Some("member"), Some("member"), &["member"]),
        RedisKind::SortedSet => (Some("member"), Some("member"), &["member", "score"]),
        _ => return None,
    };
    let deleted: std::collections::BTreeSet<usize> = changes
        .iter()
        .filter_map(|(row, change)| matches!(change, Change::Delete { .. }).then_some(*row))
        .collect();
    let loaded: std::collections::BTreeSet<String> = rows
        .iter()
        .enumerate()
        .filter(|(row, _)| !deleted.contains(row))
        .filter_map(|(_, values)| {
            values
                .first()
                .filter(|value| !crate::edit_model::is_cut(value))
                .and_then(DbCell::as_str)
                .map(str::to_owned)
        })
        .collect();
    let mut seen = loaded;
    for (row, change) in changes {
        let Change::Insert { values } = change else {
            continue;
        };
        if let Some(missing) = required.iter().find(|name| !values.contains_key(**name)) {
            return Some((*row, missing_message(missing)));
        }
        let name = column
            .and_then(|name| values.get(name))
            .and_then(DbCell::as_str);
        if let Some(name) = name {
            if !seen.insert(name.to_owned()) {
                let noun = label.unwrap_or("member");
                return Some((*row, format!("The {noun} \"{name}\" is there twice.")));
            }
        }
    }
    None
}

fn missing_message(column: &str) -> String {
    match column {
        "field" => "Enter a field name for the new row.".into(),
        "member" => "Enter a member for the new row.".into(),
        "score" => "Enter a score for the new row.".into(),
        _ => "Enter a value for the new row.".into(),
    }
}

pub(super) fn preview(kind: &RedisKind, key: &str, change: &Change) -> (String, bool) {
    match (kind, change) {
        (RedisKind::String, Change::Update { set, .. }) => {
            one_value("SET", key, set.get("value"), " KEEPTTL")
        }
        (RedisKind::Hash, Change::Update { key: old, set }) => {
            pair_preview("HSET", key, old.get("field"), set.get("value"))
        }
        (RedisKind::Hash, Change::Insert { values }) => {
            pair_preview("HSET", key, values.get("field"), values.get("value"))
        }
        (RedisKind::Hash, Change::Delete { key: old }) => one_arg(key, old, "field", "HDEL"),
        (RedisKind::List, Change::Update { key: old, set }) => {
            list_update(key, old, set.get("value"))
        }
        (RedisKind::List, Change::Insert { values }) => {
            one_value("RPUSH", key, values.get("value"), "")
        }
        (RedisKind::List, Change::Delete { key: old }) => list_delete(key, old),
        (RedisKind::Set, Change::Insert { values }) => one_arg(key, values, "member", "SADD"),
        (RedisKind::Set, Change::Delete { key: old }) => one_arg(key, old, "member", "SREM"),
        (RedisKind::SortedSet, Change::Update { key: old, set }) => {
            score_member(key, set.get("score"), old.get("member"))
        }
        (RedisKind::SortedSet, Change::Insert { values }) => {
            score_member(key, values.get("score"), values.get("member"))
        }
        (RedisKind::SortedSet, Change::Delete { key: old }) => one_arg(key, old, "member", "ZREM"),
        _ => ("-- This Redis value cannot use that change.".into(), false),
    }
}

fn text(value: Option<&DbCell>) -> Option<String> {
    value.map(|cell| {
        cell.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| cell.to_string())
    })
}

fn one_value(command: &str, key: &str, value: Option<&DbCell>, suffix: &str) -> (String, bool) {
    text(value).map_or_else(
        || ("-- Add a value first.".into(), false),
        |value| {
            (
                format!(
                    "{command} {} {}{suffix}",
                    crate::redis_command::quote(key),
                    crate::redis_command::quote(&value)
                ),
                true,
            )
        },
    )
}

fn pair_preview(
    command: &str,
    key: &str,
    first: Option<&DbCell>,
    second: Option<&DbCell>,
) -> (String, bool) {
    match (text(first), text(second)) {
        (Some(first), Some(second)) => (
            format!(
                "{command} {} {} {}",
                crate::redis_command::quote(key),
                crate::redis_command::quote(&first),
                crate::redis_command::quote(&second)
            ),
            true,
        ),
        _ => ("-- Add a field name and value first.".into(), false),
    }
}

fn score_member(key: &str, score: Option<&DbCell>, member: Option<&DbCell>) -> (String, bool) {
    match (text(score), text(member)) {
        (Some(score), Some(member)) => (
            format!(
                "ZADD {} {score} {}",
                crate::redis_command::quote(key),
                crate::redis_command::quote(&member)
            ),
            true,
        ),
        _ => ("-- Add a member and score first.".into(), false),
    }
}

fn list_update(
    key: &str,
    old: &BTreeMap<String, DbCell>,
    value: Option<&DbCell>,
) -> (String, bool) {
    match (text(old.get("index")), text(value)) {
        (Some(index), Some(value)) => (
            format!(
                "LSET {} {index} {}",
                crate::redis_command::quote(key),
                crate::redis_command::quote(&value)
            ),
            true,
        ),
        _ => ("-- The loaded item has no position or value.".into(), false),
    }
}

fn list_delete(key: &str, old: &BTreeMap<String, DbCell>) -> (String, bool) {
    text(old.get("index")).map_or_else(
        || ("-- The loaded item has no position.".into(), false),
        |index| {
            (
                format!(
                    "# deletes item {index} of {}",
                    crate::redis_command::quote(key)
                ),
                true,
            )
        },
    )
}

fn one_arg(
    key: &str,
    values: &BTreeMap<String, DbCell>,
    column: &str,
    command: &str,
) -> (String, bool) {
    values.get(column).and_then(DbCell::as_str).map_or_else(
        || ("-- Add a value first.".into(), false),
        |value| {
            (
                format!(
                    "{command} {} {}",
                    crate::redis_command::quote(key),
                    crate::redis_command::quote(value)
                ),
                true,
            )
        },
    )
}
