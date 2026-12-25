//! Searching the index: one result per chat, its newest matching message first.

use super::fold;
use rusqlite::{params, Connection, Row};
use std::collections::HashSet;

/// Matching messages looked through for one search.
const SCANNED: i64 = 3_000;

/// Which chats a search looks in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub project: Option<String>,
    /// "claude", "codex" or "agy".
    pub agent: Option<String>,
}

/// One chat that matched, with the message that did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub agent: String,
    pub session: String,
    pub project: String,
    pub title: String,
    pub path: String,
    pub role: String,
    pub at: i64,
    pub messages: usize,
    /// The message's place in its chat.
    pub seq: i64,
    pub text: String,
}

/// The hits shown and how many chats matched in all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub total: usize,
}

/// One message around a hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub seq: i64,
    pub role: String,
    pub at: i64,
    pub text: String,
}

const COLUMNS: &str =
    "f.agent, f.session, f.project, f.title, f.path, m.role, m.at, f.messages, m.seq, m.text";

fn hit(row: &Row<'_>) -> rusqlite::Result<Hit> {
    Ok(Hit {
        agent: row.get(0)?,
        session: row.get(1)?,
        project: row.get(2)?,
        title: row.get(3)?,
        path: row.get(4)?,
        role: row.get(5)?,
        at: row.get(6)?,
        messages: row.get::<_, i64>(7)?.max(0) as usize,
        seq: row.get(8)?,
        text: row.get(9)?,
    })
}

fn collect(
    rows: impl Iterator<Item = rusqlite::Result<Hit>>,
    limit: usize,
) -> rusqlite::Result<Found> {
    let mut seen = HashSet::new();
    let mut found = Found::default();
    for row in rows {
        let row = row?;
        if !row.session.is_empty() && seen.insert((row.agent.clone(), row.session.clone())) {
            found.total += 1;
            if found.hits.len() < limit {
                found.hits.push(row);
            }
        }
    }
    Ok(found)
}

/// The chats holding every word of `query`, each word matched from its start, newest first.
pub fn search(
    db: &Connection,
    query: &str,
    filter: &Filter,
    limit: usize,
) -> rusqlite::Result<Found> {
    let terms = fold::terms(query);
    if terms.is_empty() {
        return recent(db, filter, limit);
    }
    let wanted: Vec<String> = terms.iter().map(|term| format!("\"{term}\"*")).collect();
    let sql = format!(
        "SELECT {COLUMNS} FROM words JOIN messages m ON m.id = words.rowid JOIN files f ON f.id = m.file
         WHERE words MATCH ?1 AND (?2 IS NULL OR f.project = ?2) AND (?3 IS NULL OR f.agent = ?3)
         ORDER BY words.rowid DESC LIMIT ?4"
    );
    let mut statement = db.prepare_cached(&sql)?;
    let rows = statement.query_map(
        params![wanted.join(" "), filter.project, filter.agent, SCANNED],
        hit,
    )?;
    collect(rows, limit)
}

/// The newest chats, each with its last message, for a search with nothing typed.
pub fn recent(db: &Connection, filter: &Filter, limit: usize) -> rusqlite::Result<Found> {
    let sql = format!(
        "SELECT {COLUMNS} FROM files f JOIN messages m ON m.id =
           (SELECT id FROM messages WHERE file = f.id ORDER BY seq DESC LIMIT 1)
         WHERE (?1 IS NULL OR f.project = ?1) AND (?2 IS NULL OR f.agent = ?2)
         ORDER BY f.last_at DESC"
    );
    let mut statement = db.prepare_cached(&sql)?;
    let rows = statement.query_map(params![filter.project, filter.agent], hit)?;
    collect(rows, limit)
}

/// The messages of a chat from `before` places ahead of `seq` to `after` places past it.
pub fn context(
    db: &Connection,
    path: &str,
    seq: i64,
    before: i64,
    after: i64,
) -> rusqlite::Result<Vec<Line>> {
    let mut statement = db.prepare_cached(
        "SELECT m.seq, m.role, m.at, m.text FROM messages m JOIN files f ON f.id = m.file
         WHERE f.path = ?1 AND m.seq BETWEEN ?2 AND ?3 ORDER BY m.seq",
    )?;
    let rows = statement.query_map(params![path, seq - before, seq + after], |row| {
        Ok(Line {
            seq: row.get(0)?,
            role: row.get(1)?,
            at: row.get(2)?,
            text: row.get(3)?,
        })
    })?;
    rows.collect()
}
