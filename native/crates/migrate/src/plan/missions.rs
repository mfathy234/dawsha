//! Missions live in one SQLite file. The released one is only opened as a copy; rows are added to the
//! native one inside one transaction, so the engine here never sees half of them.

use super::{Planned, Projects};
use crate::counted;
use crate::files::{self, sha, DATABASE_MAX};
use dawsha_missions::{Mission, MissionStore};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const FILES: [&str; 3] = [
    "missions.sqlite",
    "missions.sqlite-wal",
    "missions.sqlite-journal",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub id: String,
    pub body: String,
    /// (revision, at, action)
    pub events: Vec<(i64, i64, String)>,
    /// (revision, task, sha)
    pub checkpoints: Vec<(i64, String, String)>,
}

impl Row {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "body": self.body, "events": self.events, "checkpoints": self.checkpoints})
    }

    pub fn from_json(value: &Value) -> Option<Row> {
        let list = |key: &str| value.get(key).and_then(Value::as_array).cloned();
        Some(Row {
            id: value.get("id")?.as_str()?.into(),
            body: value.get("body")?.as_str()?.into(),
            events: list("events")?
                .iter()
                .filter_map(|e| Some((e[0].as_i64()?, e[1].as_i64()?, e[2].as_str()?.into())))
                .collect(),
            checkpoints: list("checkpoints")?
                .iter()
                .filter_map(|c| {
                    Some((c[0].as_i64()?, c[1].as_str()?.into(), c[2].as_str()?.into()))
                })
                .collect(),
        })
    }
}

fn db(_: rusqlite::Error) -> String {
    "The missions file is damaged or from a newer Dawsha.".into()
}

fn read_rows(path: &Path) -> Result<Vec<Row>, String> {
    let conn = Connection::open(path).map_err(db)?;
    let mut statement = conn
        .prepare("SELECT id, body FROM missions ORDER BY rowid")
        .map_err(db)?;
    let found = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(db)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db)?;
    let mut rows = Vec::new();
    for (id, body) in found {
        let mut events = conn
            .prepare("SELECT revision, at, action FROM events WHERE mission=?1 ORDER BY revision")
            .map_err(db)?;
        let events = events
            .query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db)?;
        let mut points = conn
            .prepare("SELECT revision, task, sha FROM checkpoints WHERE mission=?1")
            .map_err(db)?;
        let checkpoints = points
            .query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db)?;
        rows.push(Row {
            id,
            body,
            events,
            checkpoints,
        });
    }
    Ok(rows)
}

/// Counts the missions of a profile from a throwaway copy, never by opening the original.
pub(crate) fn count(source: &Path) -> Result<usize, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let folder: PathBuf = std::env::temp_dir().join(format!(
        "dawsha-import-count-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        for name in FILES {
            if let Some(bytes) = files::read(&source.join("missions").join(name), DATABASE_MAX)? {
                files::write(&folder.join(name), &bytes)?;
            }
        }
        read_rows(&folder.join(FILES[0])).map(|rows| rows.len())
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}

/// Paused, with no worker holding anything, and pointing at projects the way this app names them.
fn settle(body: &str, projects: &Projects) -> Option<String> {
    serde_json::from_str::<Mission>(body).ok()?;
    let mut mission: Value = serde_json::from_str(body).ok()?;
    if mission["status"] == "running" {
        mission["status"] = "paused".into();
    }
    for progress in mission["progress"].as_array_mut()? {
        if let Some(map) = progress.as_object_mut() {
            map.remove("claim");
        }
    }
    let plan = mission.get_mut("plan")?;
    for task in plan.get_mut("tasks")?.as_array_mut()? {
        if let Some(folder) = task["repo"].as_str().and_then(|r| projects.folders.get(r)) {
            task["repo"] = folder.clone().into();
        }
    }
    if let Some(Value::Object(bases)) = plan.get_mut("bases") {
        let renamed = std::mem::take(bases)
            .into_iter()
            .map(|(repo, base)| (projects.folders.get(&repo).cloned().unwrap_or(repo), base))
            .collect();
        *bases = renamed;
    }
    Some(mission.to_string())
}

pub(super) fn database(native: &Path) -> PathBuf {
    native.join("missions").join(FILES[0])
}

fn body_of(conn: &Connection, id: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT body FROM missions WHERE id=?1", params![id], |r| {
        r.get(0)
    })
    .optional()
    .map_err(db)
}

pub(super) fn plan(
    native: &Path,
    source: &Path,
    projects: &Projects,
    planned: &mut Planned,
) -> Result<(), String> {
    let copy = source.join("missions").join(FILES[0]);
    if !copy.is_file() {
        return Ok(());
    }
    let here = if database(native).is_file() {
        read_rows(&database(native))?
    } else {
        Vec::new()
    };
    let mut unreadable = 0;
    for mut row in read_rows(&copy)? {
        let Some(body) = settle(&row.body, projects) else {
            unreadable += 1;
            continue;
        };
        row.body = body;
        match here.iter().find(|h| h.id == row.id) {
            None => planned.missions.push(row),
            Some(mine) if mine.body != row.body => planned
                .notes
                .push("A mission that changed here was kept as it is here.".into()),
            Some(_) => {}
        }
    }
    if unreadable > 0 {
        planned.notes.push(format!(
            "{} skipped: written by a newer Dawsha.",
            counted(unreadable, "mission")
        ));
    }
    if !planned.missions.is_empty() {
        planned.lines.push(format!(
            "{} added, paused",
            counted(planned.missions.len(), "mission")
        ));
    }
    Ok(())
}

/// Adds the rows that are not there yet. Running it again adds nothing.
pub(crate) fn insert(native: &Path, rows: &[Row]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let path = database(native);
    std::fs::create_dir_all(native.join("missions"))
        .map_err(|_| "The missions folder could not be made.")?;
    drop(MissionStore::open(&path)?);
    let mut conn = Connection::open(&path).map_err(db)?;
    conn.busy_timeout(std::time::Duration::from_secs(3))
        .map_err(db)?;
    let transaction = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db)?;
    for row in rows {
        if body_of(&transaction, &row.id)?.is_some() {
            continue;
        }
        transaction
            .execute(
                "INSERT INTO missions(id, body) VALUES(?1, ?2)",
                params![row.id, row.body],
            )
            .map_err(db)?;
        for (revision, at, action) in &row.events {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO events VALUES(?1, ?2, ?3, ?4)",
                    params![row.id, revision, at, action],
                )
                .map_err(db)?;
        }
        for (revision, task, commit) in &row.checkpoints {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO checkpoints VALUES(?1, ?2, ?3, ?4)",
                    params![row.id, revision, task, commit],
                )
                .map_err(db)?;
        }
    }
    transaction.commit().map_err(db)
}

/// Takes the added rows out again, except those that changed since. Returns how many stayed.
pub(crate) fn remove(native: &Path, rows: &[(String, String)]) -> Result<usize, String> {
    if rows.is_empty() || !database(native).is_file() {
        return Ok(0);
    }
    let mut conn = Connection::open(database(native)).map_err(db)?;
    conn.busy_timeout(std::time::Duration::from_secs(3))
        .map_err(db)?;
    let transaction = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db)?;
    let mut stayed = 0;
    for (id, checksum) in rows {
        match body_of(&transaction, id)? {
            Some(body) if sha(body.as_bytes()) == *checksum => {
                for sql in [
                    "DELETE FROM missions WHERE id=?1",
                    "DELETE FROM events WHERE mission=?1",
                    "DELETE FROM checkpoints WHERE mission=?1",
                ] {
                    transaction.execute(sql, params![id]).map_err(db)?;
                }
            }
            Some(_) => stayed += 1,
            None => {}
        }
    }
    transaction.commit().map_err(db)?;
    Ok(stayed)
}
