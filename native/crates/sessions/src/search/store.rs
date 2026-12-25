//! The index file: one row per log, one per message, and the full-text table over the folded words.

use rusqlite::{params, Connection, OpenFlags};
use std::io;
use std::path::Path;
use std::time::Duration;

const FILE: &str = "chats.db";

/// How much the index may hold.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Bytes of message text kept; the oldest chats leave first.
    pub text_bytes: i64,
    /// Letters kept of one message.
    pub message_letters: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            text_bytes: 160 * 1024 * 1024,
            message_letters: 6_000,
        }
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, agent TEXT NOT NULL,
  session TEXT NOT NULL, project TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0,
  mtime INTEGER NOT NULL DEFAULT 0, offset INTEGER NOT NULL DEFAULT 0, tail BLOB, messages INTEGER NOT NULL DEFAULT 0,
  bytes INTEGER NOT NULL DEFAULT 0, last_at INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS messages(id INTEGER PRIMARY KEY, file INTEGER NOT NULL, seq INTEGER NOT NULL,
  role TEXT NOT NULL, at INTEGER NOT NULL, text TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS messages_file ON messages(file, seq);
CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(body, content='', contentless_delete=1,
  tokenize='unicode61 remove_diacritics 2', prefix='2 3');
";

/// Opens the index kept in `folder`, making it when there is none.
pub fn open(folder: &Path) -> rusqlite::Result<Connection> {
    // A folder that cannot be made shows as the open's own error.
    let _ = std::fs::create_dir_all(folder);
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
    let db = Connection::open_with_flags(folder.join(FILE), flags)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    db.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;")?;
    db.execute_batch(SCHEMA)?;
    Ok(db)
}

/// Deletes the index.
pub fn remove(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Takes a log's messages out, keeping its row.
pub(super) fn forget_messages(db: &Connection, file: i64) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM words WHERE rowid IN (SELECT id FROM messages WHERE file = ?1)",
        [file],
    )?;
    db.execute("DELETE FROM messages WHERE file = ?1", [file])?;
    db.execute(
        "UPDATE files SET messages = 0, bytes = 0 WHERE id = ?1",
        [file],
    )?;
    Ok(())
}

/// Drops the messages of the oldest chats until the text fits. Their logs count as read.
pub(super) fn enforce(db: &Connection, limits: Limits) -> rusqlite::Result<()> {
    loop {
        let total: i64 = db.query_row("SELECT COALESCE(SUM(bytes), 0) FROM files", [], |row| {
            row.get(0)
        })?;
        if total <= limits.text_bytes {
            return Ok(());
        }
        let oldest: i64 = db.query_row(
            "SELECT id FROM files WHERE bytes > 0 ORDER BY last_at LIMIT 1",
            params![],
            |row| row.get(0),
        )?;
        forget_messages(db, oldest)?;
    }
}
