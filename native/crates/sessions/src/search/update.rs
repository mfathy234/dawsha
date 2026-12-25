//! Keeps the index in step with the logs: a log with the same size and time is left alone, one that grew is read from
//! where it stopped, one that was cut or written again is read afresh, and one that is gone is forgotten.

use super::store::{enforce, forget_messages, Limits};
use super::{fold, read};
use crate::candidates::{gather, Candidate};
use crate::index::enrich;
use crate::model::{Project, ResumeQuery, SessionHomes};
use dawsha_agents::scan::Agent;
use dawsha_chat::Turn;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Letters of the first message used as a chat's title when the agent gave none.
const TITLE_LETTERS: usize = 80;

/// One log to keep in the index.
#[derive(Debug, Clone)]
pub struct Source {
    pub agent: Agent,
    /// Empty when only the log says it.
    pub session: String,
    pub project: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified_at: i64,
}

/// What one refresh did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Refresh {
    /// Logs that were opened and read.
    pub read: usize,
    /// Messages added.
    pub added: usize,
}

fn agent_word(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    }
}

/// Every log of these projects, newest first, with the Codex thread names.
pub fn sources(
    projects: &[Project],
    homes: &SessionHomes,
) -> (Vec<Source>, HashMap<String, String>) {
    let gathered = gather(projects, &ResumeQuery::default(), homes, Some(0));
    let sources = gathered
        .candidates
        .into_iter()
        .map(|found| Source {
            agent: found.agent,
            session: found.id.unwrap_or_default(),
            project: found.project_id,
            path: found.path,
            size: found.size,
            modified_at: found.modified_at,
        })
        .collect();
    (sources, gathered.names)
}

/// Brings the index up to the logs of these projects. `mask` hides secrets before a word is stored.
pub fn refresh(
    db: &Connection,
    projects: &[Project],
    homes: &SessionHomes,
    limits: Limits,
    mask: &dyn Fn(&str) -> String,
    stop: &AtomicBool,
) -> rusqlite::Result<Refresh> {
    let (sources, names) = sources(projects, homes);
    update_from(db, &sources, &names, limits, mask, stop)
}

struct Known {
    id: i64,
    size: i64,
    mtime: i64,
    offset: i64,
    tail: Vec<u8>,
    project: String,
}

fn known(db: &Connection, path: &str) -> rusqlite::Result<Option<Known>> {
    db.query_row(
        "SELECT id, size, mtime, offset, tail, project FROM files WHERE path = ?1",
        [path],
        |row| {
            Ok(Known {
                id: row.get(0)?,
                size: row.get(1)?,
                mtime: row.get(2)?,
                offset: row.get(3)?,
                tail: row.get::<_, Option<Vec<u8>>>(4)?.unwrap_or_default(),
                project: row.get(5)?,
            })
        },
    )
    .optional()
}

/// The same as [`refresh`] for a given list of logs. A log that is no longer listed leaves the index.
pub fn update_from(
    db: &Connection,
    sources: &[Source],
    names: &HashMap<String, String>,
    limits: Limits,
    mask: &dyn Fn(&str) -> String,
    stop: &AtomicBool,
) -> rusqlite::Result<Refresh> {
    let mut done = Refresh::default();
    let listed: HashSet<String> = sources
        .iter()
        .map(|source| source.path.to_string_lossy().into_owned())
        .collect();
    let gone: Vec<i64> = {
        let mut all = db.prepare("SELECT id, path FROM files")?;
        let rows = all.query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
        rows.filter_map(Result::ok)
            .filter(|(_, path)| !listed.contains(path))
            .map(|(id, _)| id)
            .collect()
    };
    for id in gone {
        forget_messages(db, id)?;
        db.execute("DELETE FROM files WHERE id = ?1", [id])?;
    }
    for source in sources {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        one(db, source, names, limits, mask, stop, &mut done)?;
    }
    Ok(done)
}

fn one(
    db: &Connection,
    source: &Source,
    names: &HashMap<String, String>,
    limits: Limits,
    mask: &dyn Fn(&str) -> String,
    stop: &AtomicBool,
    done: &mut Refresh,
) -> rusqlite::Result<()> {
    let path = source.path.to_string_lossy().into_owned();
    let (size, mtime) = (source.size as i64, source.modified_at);
    let found = known(db, &path)?;
    if let Some(found) = &found {
        if found.project != source.project {
            db.execute(
                "UPDATE files SET project = ?2 WHERE id = ?1",
                params![found.id, source.project],
            )?;
        }
        if found.size == size && found.mtime == mtime {
            return Ok(());
        }
    }
    // A log that cannot be opened now is tried again next time.
    let Ok(mut file) = File::open(&source.path) else {
        return Ok(());
    };
    done.read += 1;
    let (id, mut offset) = match found {
        Some(found) => {
            let offset = found.offset.max(0) as u64;
            let appended = offset <= source.size
                && read::tail(&mut file, offset).is_ok_and(|tail| tail == found.tail);
            if !appended {
                forget_messages(db, found.id)?;
            }
            (found.id, if appended { offset } else { 0 })
        }
        None => {
            db.execute(
                "INSERT INTO files(path, agent, session, project) VALUES (?1, ?2, ?3, ?4)",
                params![
                    path,
                    agent_word(source.agent),
                    source.session,
                    source.project
                ],
            )?;
            (db.last_insert_rowid(), 0)
        }
    };
    describe(db, id, source, names, mask)?;
    while offset < source.size && !stop.load(Ordering::Relaxed) {
        let Ok((turns, next)) =
            read::block(&mut file, agent_word(source.agent), offset, source.size)
        else {
            return Ok(());
        };
        if next == offset {
            break;
        }
        offset = next;
        let tail = read::tail(&mut file, offset).unwrap_or_default();
        let change = db.unchecked_transaction()?;
        done.added += add(&change, id, &turns, mtime, limits, mask)?;
        change.execute(
            "UPDATE files SET offset = ?2, tail = ?3 WHERE id = ?1",
            params![id, offset as i64, tail],
        )?;
        enforce(&change, limits)?;
        change.commit()?;
    }
    if !stop.load(Ordering::Relaxed) {
        db.execute(
            "UPDATE files SET size = ?2, mtime = ?3 WHERE id = ?1",
            params![id, size, mtime],
        )?;
    }
    Ok(())
}

/// The session id and title, as the session list reads them.
fn describe(
    db: &Connection,
    id: i64,
    source: &Source,
    names: &HashMap<String, String>,
    mask: &dyn Fn(&str) -> String,
) -> rusqlite::Result<()> {
    let candidate = Candidate {
        agent: source.agent,
        id: (!source.session.is_empty()).then(|| source.session.clone()),
        path: source.path.clone(),
        project_id: source.project.clone(),
        modified_at: source.modified_at,
        size: source.size,
    };
    if let Some(session) = enrich(&candidate, names) {
        db.execute(
            "UPDATE files SET session = ?2, title = ?3 WHERE id = ?1",
            params![id, session.id, mask(&session.title)],
        )?;
    }
    Ok(())
}

fn add(
    db: &Connection,
    file: i64,
    turns: &[Turn],
    mtime: i64,
    limits: Limits,
    mask: &dyn Fn(&str) -> String,
) -> rusqlite::Result<usize> {
    let mut seq: i64 = db.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM messages WHERE file = ?1",
        [file],
        |row| row.get(0),
    )?;
    let (mut bytes, mut latest, mut added) = (0, 0, 0);
    let mut first = None;
    let mut message = db.prepare_cached(
        "INSERT OR IGNORE INTO messages(id, file, seq, role, at, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    let mut words = db.prepare_cached("INSERT INTO words(rowid, body) VALUES (?1, ?2)")?;
    for turn in turns {
        let end = turn
            .text
            .char_indices()
            .nth(limits.message_letters)
            .map_or(turn.text.len(), |(at, _)| at);
        let text = mask(&turn.text[..end]);
        let at = turn.at.unwrap_or(mtime).max(0);
        seq += 1;
        // The row number carries the time, so the newest matches come first without sorting.
        let mut row = at.saturating_mul(1000);
        while message.execute(params![row, file, seq, turn.role, at, text])? == 0 {
            row += 1;
        }
        words.execute(params![row, fold::indexed(&text)])?;
        if turn.role == "user" && first.is_none() {
            first = Some(text.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        bytes += text.len() as i64;
        latest = latest.max(at);
        added += 1;
    }
    db.execute(
        "UPDATE files SET messages = messages + ?2, bytes = bytes + ?3, last_at = MAX(last_at, ?4) WHERE id = ?1",
        params![file, added as i64, bytes, latest],
    )?;
    if let Some(first) = first {
        let title: String = first.chars().take(TITLE_LETTERS).collect();
        db.execute(
            "UPDATE files SET title = ?2 WHERE id = ?1 AND title = ''",
            params![file, title],
        )?;
    }
    Ok(added)
}
