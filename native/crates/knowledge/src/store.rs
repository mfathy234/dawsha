//! The file the facts are kept in, its rows and the history that lets every change be undone.

use crate::{Fact, FileLink, Kind, Result, Source, State, BIN_AGE, WAITING_AGE};
use dawsha_sessions::search::fold;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior};
use std::path::Path;
use std::time::Duration;

const FILE: &str = "knowledge.db";
/// Changes remembered for one fact.
const HISTORY_MAX: i64 = 50;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS facts(id INTEGER PRIMARY KEY AUTOINCREMENT, project TEXT NOT NULL, kind TEXT NOT NULL,
  title TEXT NOT NULL, body TEXT NOT NULL, why TEXT NOT NULL, files TEXT NOT NULL, agent TEXT NOT NULL,
  session TEXT NOT NULL, pane TEXT NOT NULL, origin TEXT NOT NULL, state TEXT NOT NULL, pinned INTEGER NOT NULL,
  runnable INTEGER NOT NULL, created_at INTEGER NOT NULL, confirmed_at INTEGER NOT NULL, found INTEGER NOT NULL,
  found_at INTEGER NOT NULL, reported TEXT, replaces INTEGER, removed_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS facts_project ON facts(project, state);
CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY AUTOINCREMENT, batch INTEGER NOT NULL,
  fact INTEGER NOT NULL, at INTEGER NOT NULL, who TEXT NOT NULL, pane TEXT NOT NULL, what TEXT NOT NULL, before TEXT);
CREATE INDEX IF NOT EXISTS history_fact ON history(fact, id);
CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(body, content='', contentless_delete=1,
  tokenize='unicode61 remove_diacritics 2', prefix='2 3');
";

const COLUMNS: &str =
    "id, kind, title, body, why, files, agent, session, pane, origin, state, pinned, runnable,
  created_at, confirmed_at, found, found_at, reported, replaces, removed_at";

/// One line of a fact's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub fact: i64,
    pub at: i64,
    pub who: String,
    pub what: String,
}

/// The open store.
pub struct Store {
    pub(crate) db: Connection,
    pub(crate) per_session: usize,
}

fn word(state: State) -> &'static str {
    match state {
        State::Waiting => "waiting",
        State::Kept => "kept",
        State::Replaced => "replaced",
        State::Removed => "removed",
    }
}

fn state_of(word: &str) -> State {
    match word {
        "kept" => State::Kept,
        "waiting" => State::Waiting,
        "replaced" => State::Replaced,
        _ => State::Removed,
    }
}

fn row(row: &Row<'_>) -> rusqlite::Result<Fact> {
    let kind: String = row.get(1)?;
    let files: String = row.get(5)?;
    let state: String = row.get(10)?;
    Ok(Fact {
        id: row.get(0)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Gotcha),
        title: row.get(2)?,
        body: row.get(3)?,
        why: row.get(4)?,
        files: serde_json::from_str::<Vec<FileLink>>(&files).unwrap_or_default(),
        source: Source {
            agent: row.get(6)?,
            session: row.get(7)?,
            pane: row.get(8)?,
            title: row.get(9)?,
        },
        state: state_of(&state),
        pinned: row.get(11)?,
        runnable: row.get(12)?,
        created_at: row.get(13)?,
        confirmed_at: row.get(14)?,
        found: row.get(15)?,
        found_at: row.get(16)?,
        reported: row.get(17)?,
        replaces: row.get(18)?,
        removed_at: row.get(19)?,
    })
}

pub(crate) fn load(db: &Connection, project: &str, id: i64) -> rusqlite::Result<Option<Fact>> {
    let sql = format!("SELECT {COLUMNS} FROM facts WHERE id = ?1 AND project = ?2");
    db.query_row(&sql, params![id, project], row).optional()
}

pub(crate) fn all(db: &Connection, project: &str) -> rusqlite::Result<Vec<Fact>> {
    let sql = format!("SELECT {COLUMNS} FROM facts WHERE project = ?1 ORDER BY id DESC");
    let mut statement = db.prepare_cached(&sql)?;
    let rows = statement.query_map([project], row)?;
    rows.collect()
}

fn index(db: &Connection, fact: &Fact) -> rusqlite::Result<()> {
    let files: Vec<&str> = fact.files.iter().map(|file| file.path.as_str()).collect();
    let files = files.join(" ");
    let text = [&fact.title, &fact.body, &fact.why, &files].map(String::as_str);
    db.execute("DELETE FROM words WHERE rowid = ?1", [fact.id])?;
    db.execute(
        "INSERT INTO words(rowid, body) VALUES (?1, ?2)",
        params![fact.id, fold::indexed(&text.join("\n"))],
    )?;
    Ok(())
}

/// Writes every column of a fact; an id of 0 makes a new one. Returns the id.
fn put(db: &Connection, project: &str, fact: &Fact) -> rusqlite::Result<i64> {
    let files = serde_json::to_string(&fact.files).unwrap_or_else(|_| "[]".into());
    db.execute(
        "INSERT OR REPLACE INTO facts(id, project, kind, title, body, why, files, agent, session, pane, origin, state,
           pinned, runnable, created_at, confirmed_at, found, found_at, reported, replaces, removed_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
        params![
            (fact.id > 0).then_some(fact.id),
            project,
            fact.kind.word(),
            fact.title,
            fact.body,
            fact.why,
            files,
            fact.source.agent,
            fact.source.session,
            fact.source.pane,
            fact.source.title,
            word(fact.state),
            fact.pinned,
            fact.runnable,
            fact.created_at,
            fact.confirmed_at,
            fact.found,
            fact.found_at,
            fact.reported,
            fact.replaces,
            fact.removed_at,
        ],
    )?;
    let id = if fact.id > 0 {
        fact.id
    } else {
        db.last_insert_rowid()
    };
    index(db, &Fact { id, ..fact.clone() })?;
    Ok(id)
}

/// Who made a change and when.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stamp<'a> {
    pub who: &'a Source,
    pub what: &'static str,
    pub now: i64,
}

/// Saves `after` with what it was before. Changes sharing a `batch` are undone together; 0 starts one.
pub(crate) fn change(
    db: &Connection,
    project: &str,
    before: Option<&Fact>,
    after: &Fact,
    stamp: Stamp<'_>,
    batch: i64,
) -> rusqlite::Result<(i64, i64)> {
    let id = put(db, project, after)?;
    let was = before.and_then(|fact| serde_json::to_string(fact).ok());
    db.execute(
        "INSERT INTO history(batch, fact, at, who, pane, what, before) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![batch, id, stamp.now, stamp.who.name(), stamp.who.pane, stamp.what, was],
    )?;
    let entry = db.last_insert_rowid();
    let batch = if batch > 0 { batch } else { entry };
    db.execute(
        "UPDATE history SET batch = ?1 WHERE id = ?2",
        params![batch, entry],
    )?;
    // The person's lines have no pane. Each side keeps its own latest ones, so an agent's never push out theirs.
    db.execute(
        "DELETE FROM history WHERE fact = ?1 AND (pane = '') = (?3 = '') AND id NOT IN
           (SELECT id FROM history WHERE fact = ?1 AND (pane = '') = (?3 = '') ORDER BY id DESC LIMIT ?2)",
        params![id, HISTORY_MAX, stamp.who.pane],
    )?;
    Ok((id, batch))
}

/// Rewrites the word index, so nothing of an erased fact stays in it.
pub(crate) fn optimize(db: &Connection) -> rusqlite::Result<()> {
    db.execute("INSERT INTO words(words) VALUES('optimize')", [])?;
    Ok(())
}

/// Takes a fact out for good, with its words and history.
pub(crate) fn erase(db: &Connection, id: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM words WHERE rowid = ?1", [id])?;
    db.execute("DELETE FROM history WHERE fact = ?1", [id])?;
    db.execute("DELETE FROM facts WHERE id = ?1", [id])?;
    Ok(())
}

fn ids(db: &Connection, sql: &str, value: impl rusqlite::ToSql) -> rusqlite::Result<Vec<i64>> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([value], |row| row.get(0))?;
    rows.collect()
}

impl Store {
    /// Opens the store kept in `folder`, making it when there is none.
    pub fn open(folder: &Path) -> Result<Store> {
        // A folder that cannot be made shows as the open's own error.
        let _ = std::fs::create_dir_all(folder);
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let db = Connection::open_with_flags(folder.join(FILE), flags)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        db.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;")?;
        db.execute_batch(SCHEMA)?;
        Ok(Store {
            db,
            per_session: crate::PER_SESSION,
        })
    }

    /// Runs `work` as one write: all of it is saved or none, and limits read inside it hold.
    pub(crate) fn write<T>(&mut self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let held = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = work(&held)?;
        held.commit()?;
        Ok(done)
    }

    /// Every fact of a project, the newest first.
    pub fn facts(&self, project: &str) -> Result<Vec<Fact>> {
        Ok(all(&self.db, project)?)
    }

    pub fn fact(&self, project: &str, id: i64) -> Result<Option<Fact>> {
        Ok(load(&self.db, project, id)?)
    }

    /// The changes of one fact, the newest first.
    pub fn history(&self, project: &str, id: i64) -> Result<Vec<Entry>> {
        let mut statement = self.db.prepare(
            "SELECT h.id, h.fact, h.at, h.who, h.what FROM history h JOIN facts f ON f.id = h.fact
             WHERE h.fact = ?1 AND f.project = ?2 ORDER BY h.id DESC",
        )?;
        let rows = statement.query_map(params![id, project], |row| {
            Ok(Entry {
                id: row.get(0)?,
                fact: row.get(1)?,
                at: row.get(2)?,
                who: row.get(3)?,
                what: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The projects that hold any fact.
    pub fn projects(&self) -> Result<Vec<String>> {
        let mut statement = self.db.prepare("SELECT DISTINCT project FROM facts")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Proposals waiting in all projects.
    pub fn waiting(&self) -> Result<usize> {
        let count: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM facts WHERE state = 'waiting'",
            [],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    /// Moves proposals nobody found to the bin and empties what the bin held too long.
    pub fn sweep(&mut self, now: i64) -> Result<()> {
        self.write(|db| {
            db.execute(
                "UPDATE facts SET state = 'removed', removed_at = ?1
                 WHERE state = 'waiting' AND found = 0 AND created_at < ?2",
                params![now, now - WAITING_AGE],
            )?;
            let old = ids(
                db,
                "SELECT id FROM facts WHERE state = 'removed' AND removed_at < ?1",
                now - BIN_AGE,
            )?;
            for id in old {
                erase(db, id)?;
            }
            Ok(optimize(db)?)
        })
    }

    /// Deletes all of a project's facts for good.
    pub fn delete_project(&mut self, project: &str) -> Result<usize> {
        let count = self.write(|db| {
            let held = ids(db, "SELECT id FROM facts WHERE project = ?1", project)?;
            for id in &held {
                erase(db, *id)?;
            }
            Ok(held.len())
        })?;
        optimize(&self.db)?;
        Ok(count)
    }
}
