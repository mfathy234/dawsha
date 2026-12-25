//! The MCP tools of `dawsha-db`: the person's saved database connections, as far as they let the calling session read
//! them. Nothing here changes data; a statement that may write waits in the pane for the person.

use std::io::{self, BufRead, Write};

use crate::missions_mcp::{serve, Server};
use serde_json::{json, Value};

/// The tools in the order the MCP page lists them.
pub const TOOLS: [&str; 7] = [
    "db_connections",
    "db_tables",
    "db_describe",
    "db_show_table",
    "db_write_query",
    "db_run_query",
    "db_result",
];
/// The most characters of a statement.
pub const SQL_MAX: usize = 20_000;
/// The most characters of a query's title.
pub const TITLE_MAX: usize = 40;
const NAME_MAX: usize = 200;

const WRONG: &str = "Invalid tool arguments.";

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

fn tools() -> Value {
    let name = json!({ "type": "string", "minLength": 1, "maxLength": NAME_MAX });
    let sql = json!({ "type": "string", "minLength": 1, "maxLength": SQL_MAX });
    let title = json!({ "type": "string", "maxLength": TITLE_MAX });
    let query = json!({ "connection": name, "sql": sql, "title": title });
    let table = json!({ "connection": name, "table": name });
    json!([
        tool(
            "db_connections",
            "Start here for anything about the person's databases: their saved connections, and what the database pane shows. Use these tools, not a shell client.",
            json!({}),
            &[],
        ),
        tool(
            "db_tables",
            "List the tables and views of a connection. The person is asked before the first read.",
            json!({ "connection": name, "filter": name }),
            &["connection"],
        ),
        tool(
            "db_describe",
            "Columns, types and key of a table.",
            table.clone(),
            &["connection", "table"],
        ),
        tool(
            "db_show_table",
            "When the person says \"show me\" a table: open it in the database pane beside their terminals.",
            table,
            &["connection", "table"],
        ),
        tool(
            "db_write_query",
            "Whenever the person asks you to write, draft or change a query, also when they say not to run it: put it in the database pane instead of printing it in the chat. It does not run; they read it there and run it. Break it into lines, one clause per line.",
            query.clone(),
            &["connection", "sql"],
        ),
        tool(
            "db_run_query",
            "When the person says \"show me\" data: run one statement and show the rows in the database pane. Break it into lines, one clause per line. Only a plain SELECT (or WITH ... SELECT) runs by itself: write it with no comments, no backslashes, one statement, and only common functions such as count, sum, coalesce or lower. Anything else, including SHOW, EXPLAIN and PRAGMA, is only placed there and waits for the person.",
            query,
            &["connection", "sql"],
        ),
        tool(
            "db_result",
            "The outcome of your last query in the pane, and the rows the person selected there.",
            json!({}),
            &[],
        ),
    ])
}

fn line(value: Option<&Value>, max: usize) -> Result<String, String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.chars().count() <= max)
        .filter(|text| !text.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| WRONG.to_owned())
}

fn statement(value: Option<&Value>) -> Result<String, String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.chars().count() <= SQL_MAX)
        .filter(|text| {
            !text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("Give a statement of at most {SQL_MAX} characters."))
}

/// Maps a validated tool call to the words sent to the window.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let (word, allowed): (&str, &[&str]) = match name {
        "db_connections" => ("connections", &[]),
        "db_tables" => ("tables", &["connection", "filter"]),
        "db_describe" => ("describe", &["connection", "table"]),
        "db_show_table" => ("show", &["connection", "table"]),
        "db_write_query" => ("write", &["connection", "sql", "title"]),
        "db_run_query" => ("run", &["connection", "sql", "title"]),
        "db_result" => ("result", &[]),
        _ => return Err("Unknown tool.".into()),
    };
    let input = input
        .as_object()
        .filter(|input| input.keys().all(|key| allowed.contains(&key.as_str())))
        .ok_or(WRONG)?;
    let mut words = vec!["db".to_owned(), word.to_owned()];
    if allowed.contains(&"connection") {
        words.push(line(input.get("connection"), NAME_MAX)?);
    }
    if allowed.contains(&"table") {
        words.push(line(input.get("table"), NAME_MAX)?);
    }
    if allowed.contains(&"sql") {
        words.push(statement(input.get("sql"))?);
    }
    for (key, max) in [("filter", NAME_MAX), ("title", TITLE_MAX)] {
        if allowed.contains(&key) {
            words.push(match input.get(key) {
                None => String::new(),
                Some(value) if value.as_str() == Some("") => String::new(),
                value => line(value, max)?,
            });
        }
    }
    Ok(words)
}

/// Serves the database tools over stdio.
pub fn serve_db<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-db",
        tools,
        request_args,
    };
    serve(input, output, send, &server)
}
