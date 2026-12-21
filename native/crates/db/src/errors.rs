//! Friendly database error classification.
use crate::types::Engine;

/// Sanitized user-facing error message for database failures.
pub fn friendly_error(
    engine: Engine,
    message: &str,
    host: &str,
    port: u16,
    file: Option<&str>,
) -> String {
    let place = if engine == Engine::Sqlite {
        file.unwrap_or("the file").to_owned()
    } else {
        format!("{host}:{port}")
    };
    let text = message.to_lowercase();
    if text.contains("unable to open database") || text.contains("cantopen") {
        return "The database file could not be opened. Check the path and that it is a SQLite file.".into();
    }
    if text.contains("file is not a database") {
        return "That file is not a SQLite database.".into();
    }
    if text.contains("readonly") || text.contains("read-only") {
        return "The database refused the change because it is read only.".into();
    }
    if message.contains("ECONNREFUSED") {
        return format!("Nothing is listening at {place}. Check that the database server is running and the port is right.");
    }
    if message.contains("28P01")
        || text.contains("authentication failed")
        || text.contains("login failed")
    {
        return "The server refused the user name or password. Check them and try again.".into();
    }
    let clean = message
        .lines()
        .next()
        .unwrap_or("Something went wrong.")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    clean.chars().take(300).collect()
}
