//! Guarded Redis row edits.

use crate::{
    edit_apply::{Change, EditInfo},
    edit_model,
    redis_client::RedisClient,
    redis_edit::RedisKind,
    redis_values,
};
use redis::Value;
use serde_json::Value as Json;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

impl RedisClient {
    /// Applies edits only after Redis confirms the loaded values still match.
    pub fn apply_marking(
        &self,
        info: &EditInfo,
        changes: &[Change],
        failed: &Arc<AtomicUsize>,
    ) -> Result<usize, String> {
        failed.store(0, Ordering::SeqCst);
        if changes.is_empty() {
            return Ok(0);
        }
        let kind = kind_from_info(info)?;
        for change in changes {
            check_shape(&kind, change)?;
        }
        let key = info.table.as_bytes().to_vec();
        let tombstone = tombstone(&key);
        self.run(&[b"WATCH".to_vec(), key.clone()])?;
        let check = self.check(&kind, &key, changes, &tombstone, failed);
        if let Err(error) = check {
            self.cancel(false);
            return Err(error);
        }
        let result = self.finish(&kind, &key, changes, &tombstone);
        if result.is_err() {
            self.cancel(true);
        }
        result
    }

    /// Reads every loaded value again; the first one that differs stops the save.
    fn check(
        &self,
        kind: &RedisKind,
        key: &[u8],
        changes: &[Change],
        tombstone: &[u8],
        failed: &AtomicUsize,
    ) -> Result<(), String> {
        let actual = self.run(&[b"TYPE".to_vec(), key.to_vec()])?;
        if redis_values::string(&actual) != kind.name() {
            return Err("This key changed on the server after it was read. Reload to see it. Nothing was written.".into());
        }
        for (index, change) in changes.iter().enumerate() {
            if !replaces_deleted(changes, change) && !self.change_matches(kind, key, change)? {
                failed.store(index + 1, Ordering::SeqCst);
                return Err("This element changed on the server after it was read. Reload to see it. Nothing was written.".into());
            }
        }
        let deletes = changes
            .iter()
            .any(|change| matches!(change, Change::Delete { .. }));
        if *kind == RedisKind::List
            && deletes
            && self.run(&[b"LPOS".to_vec(), key.to_vec(), tombstone.to_vec()])? != Value::Nil
        {
            return Err("The list changed while saving. Nothing was written.".into());
        }
        Ok(())
    }

    fn cancel(&self, in_multi: bool) {
        let command = if in_multi {
            b"DISCARD".as_slice()
        } else {
            b"UNWATCH".as_slice()
        };
        let _ = self.run(&[command.to_vec()]);
    }

    fn change_matches(
        &self,
        kind: &RedisKind,
        key: &[u8],
        change: &Change,
    ) -> Result<bool, String> {
        match (kind, change) {
            (RedisKind::String, Change::Update { key: old, .. }) => self.string_matches(key, old),
            (RedisKind::Hash, change) => self.hash_matches(key, change),
            (RedisKind::List, change) => self.list_matches(key, change),
            (RedisKind::Set, change) => self.set_matches(key, change),
            (RedisKind::SortedSet, change) => self.sorted_matches(key, change),
            _ => Ok(false),
        }
    }

    fn string_matches(
        &self,
        key: &[u8],
        old: &std::collections::BTreeMap<String, Json>,
    ) -> Result<bool, String> {
        compare(
            self.run(&[b"GET".to_vec(), key.to_vec()])?,
            old.get("value"),
        )
    }

    fn hash_matches(&self, key: &[u8], change: &Change) -> Result<bool, String> {
        match change {
            Change::Update { key: old, .. } | Change::Delete { key: old } => {
                let field = json_bytes(required(old, "field")?);
                compare(
                    self.run(&[b"HGET".to_vec(), key.to_vec(), field])?,
                    old.get("value"),
                )
            }
            Change::Insert { values } => {
                let field = json_bytes(required(values, "field")?);
                Ok(self.run(&[b"HEXISTS".to_vec(), key.to_vec(), field])? == Value::Int(0))
            }
        }
    }

    fn list_matches(&self, key: &[u8], change: &Change) -> Result<bool, String> {
        match change {
            Change::Update { key: old, .. } | Change::Delete { key: old } => {
                let index = json_bytes(required(old, "index")?);
                compare(
                    self.run(&[b"LINDEX".to_vec(), key.to_vec(), index])?,
                    old.get("value"),
                )
            }
            Change::Insert { .. } => Ok(true),
        }
    }

    fn set_matches(&self, key: &[u8], change: &Change) -> Result<bool, String> {
        let (values, expected) = match change {
            Change::Update { key, .. } | Change::Delete { key } => (key, 1),
            Change::Insert { values } => (values, 0),
        };
        let member = json_bytes(required(values, "member")?);
        Ok(self.run(&[b"SISMEMBER".to_vec(), key.to_vec(), member])? == Value::Int(expected))
    }

    fn sorted_matches(&self, key: &[u8], change: &Change) -> Result<bool, String> {
        match change {
            Change::Update { key: old, .. } | Change::Delete { key: old } => {
                let member = json_bytes(required(old, "member")?);
                compare_score(
                    self.run(&[b"ZSCORE".to_vec(), key.to_vec(), member])?,
                    old.get("score"),
                )
            }
            Change::Insert { values } => {
                let member = json_bytes(required(values, "member")?);
                Ok(self.run(&[b"ZSCORE".to_vec(), key.to_vec(), member])? == Value::Nil)
            }
        }
    }

    fn finish(
        &self,
        kind: &RedisKind,
        key: &[u8],
        changes: &[Change],
        tombstone: &[u8],
    ) -> Result<usize, String> {
        self.run(&[b"MULTI".to_vec()])?;
        for variant in 0..3 {
            for change in changes
                .iter()
                .filter(|change| change_rank(change) == variant)
            {
                self.queue_change(kind, key, change, tombstone)?;
            }
        }
        if *kind == RedisKind::List
            && changes
                .iter()
                .any(|change| matches!(change, Change::Delete { .. }))
        {
            self.run(&[
                b"LREM".to_vec(),
                key.to_vec(),
                b"0".to_vec(),
                tombstone.to_vec(),
            ])?;
        }
        match self.run(&[b"EXEC".to_vec()])? {
            Value::Nil => Err("The key changed while saving. Nothing was written.".into()),
            Value::Array(results)
                if results
                    .iter()
                    .any(|value| matches!(value, Value::ServerError(_))) =>
            {
                let detail = results
                    .iter()
                    .find_map(crate::redis_client::server_value_error)
                    .unwrap_or_else(|| "Redis error".into());
                let message = if changes.len() == 1 {
                    format!("Redis refused this change: {detail}. Nothing was written.")
                } else {
                    format!("Redis refused part of this save: {detail}. Reload the key to see what was written.")
                };
                Err(message)
            }
            _ => Ok(changes.len()),
        }
    }

    fn queue_change(
        &self,
        kind: &RedisKind,
        key: &[u8],
        change: &Change,
        tombstone: &[u8],
    ) -> Result<(), String> {
        let (old, new) = match change {
            Change::Update { key, set } => (key, set),
            Change::Insert { values } | Change::Delete { key: values } => (values, values),
        };
        if *kind == RedisKind::List && matches!(change, Change::Delete { .. }) {
            return self
                .run(&[
                    b"LSET".to_vec(),
                    key.to_vec(),
                    json_bytes(required(old, "index")?),
                    tombstone.to_vec(),
                ])
                .map(|_| ());
        }
        let command = command_for(kind, change)?;
        let args = queue_args(kind, command, key, old, new)?;
        self.run(&args).map(|_| ())
    }
}

fn command_for(kind: &RedisKind, change: &Change) -> Result<&'static str, String> {
    match (kind, change) {
        (RedisKind::String, Change::Update { .. }) => Ok("SET"),
        (RedisKind::Hash, Change::Update { .. } | Change::Insert { .. }) => Ok("HSET"),
        (RedisKind::Hash, Change::Delete { .. }) => Ok("HDEL"),
        (RedisKind::List, Change::Update { .. }) => Ok("LSET"),
        (RedisKind::List, Change::Insert { .. }) => Ok("RPUSH"),
        (RedisKind::Set, Change::Insert { .. }) => Ok("SADD"),
        (RedisKind::Set, Change::Delete { .. }) => Ok("SREM"),
        (RedisKind::SortedSet, Change::Update { .. } | Change::Insert { .. }) => Ok("ZADD"),
        (RedisKind::SortedSet, Change::Delete { .. }) => Ok("ZREM"),
        (_, Change::Insert { .. }) => Err("This Redis value cannot add rows.".into()),
        (_, Change::Delete { .. }) => Err("This Redis value cannot delete rows.".into()),
        _ => Err("This Redis value cannot be changed here.".into()),
    }
}

fn queue_args(
    kind: &RedisKind,
    command: &str,
    key: &[u8],
    old: &std::collections::BTreeMap<String, Json>,
    new: &std::collections::BTreeMap<String, Json>,
) -> Result<Vec<Vec<u8>>, String> {
    let mut args = vec![command.as_bytes().to_vec(), key.to_vec()];
    match kind {
        RedisKind::String => {
            args.push(json_bytes(required(new, "value")?));
            args.push(b"KEEPTTL".to_vec());
        }
        RedisKind::Hash => {
            args.push(json_bytes(required(old, "field")?));
            if command == "HSET" {
                args.push(json_bytes(required(new, "value")?));
            }
        }
        RedisKind::List if command == "LSET" => {
            args.push(json_bytes(required(old, "index")?));
            args.push(json_bytes(required(new, "value")?));
        }
        RedisKind::List => args.push(json_bytes(required(new, "value")?)),
        RedisKind::Set => args.push(json_bytes(required(old, "member")?)),
        RedisKind::SortedSet => {
            if command == "ZADD" {
                args.push(json_bytes(required(new, "score")?));
            }
            args.push(json_bytes(required(old, "member")?));
        }
        _ => return Err("This Redis value cannot be changed here.".into()),
    }
    Ok(args)
}

fn kind_from_info(info: &EditInfo) -> Result<RedisKind, String> {
    info.columns
        .first()
        .map(|column| RedisKind::from_name(&column.type_name))
        .ok_or_else(|| "This key has no editable values.".to_owned())
}
/// A new row may take the name of a row that the same save deletes: deletes run first.
fn replaces_deleted(changes: &[Change], change: &Change) -> bool {
    let Change::Insert { values } = change else {
        return false;
    };
    ["field", "member"].iter().any(|name| {
        values.get(*name).is_some_and(|new| {
            changes
                .iter()
                .any(|other| matches!(other, Change::Delete { key } if key.get(*name) == Some(new)))
        })
    })
}
fn change_rank(change: &Change) -> usize {
    match change {
        Change::Update { .. } => 0,
        Change::Delete { .. } => 1,
        Change::Insert { .. } => 2,
    }
}
fn tombstone(key: &[u8]) -> Vec<u8> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("\0dawsha:{}:{}:{}", std::process::id(), key.len(), stamp).into_bytes()
}
fn required<'a>(
    values: &'a std::collections::BTreeMap<String, Json>,
    name: &str,
) -> Result<&'a Json, String> {
    values
        .get(name)
        .ok_or_else(|| format!("The {name} value is missing."))
}
fn json_bytes(value: &Json) -> Vec<u8> {
    value.as_str().map_or_else(
        || value.to_string().into_bytes(),
        |text| text.as_bytes().to_vec(),
    )
}
fn compare(actual: Value, loaded: Option<&Json>) -> Result<bool, String> {
    let Some(loaded) = loaded else {
        return Ok(false);
    };
    if edit_model::is_cut(loaded)
        || loaded
            .as_str()
            .is_some_and(|text| text.starts_with("<binary "))
        || matches!(actual, Value::BulkString(ref bytes) if std::str::from_utf8(bytes).is_err())
    {
        return Ok(false);
    }
    Ok(redis_values::cell(&actual) == *loaded)
}
fn compare_score(actual: Value, loaded: Option<&Json>) -> Result<bool, String> {
    let Some(loaded) = loaded else {
        return Ok(false);
    };
    if edit_model::is_cut(loaded) {
        return Ok(false);
    }
    let actual = redis_values::string(&actual).parse::<f64>().ok();
    Ok(loaded
        .as_f64()
        .zip(actual)
        .is_some_and(|(left, right)| left == right))
}
fn check_shape(kind: &RedisKind, change: &Change) -> Result<(), String> {
    let (old, new) = match change {
        Change::Update { key, set } => (Some(key), Some(set)),
        Change::Insert { values } => (None, Some(values)),
        Change::Delete { key } => (Some(key), None),
    };
    let needs = match kind {
        RedisKind::String => vec![(new, "value")],
        RedisKind::Hash => vec![(old.or(new), "field"), (new, "value")],
        RedisKind::List => vec![(old, "index"), (new, "value")],
        RedisKind::Set => vec![(old.or(new), "member")],
        RedisKind::SortedSet => vec![(old.or(new), "member"), (new, "score")],
        _ => return Err("This Redis value cannot be changed here.".into()),
    };
    for (map, name) in needs {
        if let Some(map) = map {
            required(map, name)?;
        }
    }
    Ok(())
}
