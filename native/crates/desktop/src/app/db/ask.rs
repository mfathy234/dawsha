//! "Ask agent": puts the shown table and its columns in a session's prompt, without sending it.

use super::{DbMenu, DocKind};
use crate::app::{App, Msg, LAUNCHERS};
use iced::Task;

/// Most columns a prompt lists.
const COLUMNS: usize = 80;

/// The table on screen, with its columns when they have been read.
pub(crate) fn picked(app: &App) -> Option<(&str, &str)> {
    match &app.db.active_doc()?.kind {
        DocKind::Table { schema, table } => Some((schema, table)),
        DocKind::Query { .. } => None,
    }
}

/// The released app's question about a table's structure.
fn prompt(app: &App) -> Option<String> {
    let (schema, table) = picked(app)?;
    let info = app.db.active_doc()?.info.as_ref()?;
    let engine = match app.db.engine() {
        "postgres" => "PostgreSQL",
        "mysql" => "MySQL",
        "sqlserver" => "SQL Server",
        "mongodb" => "MongoDB",
        _ => "SQLite",
    };
    let database = match app.db.selected_database.as_str() {
        "" => app.db.connection_text("database"),
        chosen => chosen,
    };
    let name: Vec<&str> = [database, schema, table]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    let mut lines = vec![
        format!("Help me with the {engine} table {}.", name.join(".")),
        String::new(),
        format!("Columns ({}):", info.columns.len()),
    ];
    lines.extend(info.columns.iter().take(COLUMNS).map(|column| {
        let key = if info.key.contains(&column.name) {
            ", primary key"
        } else {
            ""
        };
        let null = if column.nullable {
            ", nullable"
        } else {
            ", not null"
        };
        format!("- {}: {}{key}{null}", column.name, column.type_name)
    }));
    if info.columns.len() > COLUMNS {
        lines.push(format!("- … and {} more", info.columns.len() - COLUMNS));
    }
    lines.push(String::new());
    lines.push("Review this schema against the code in this project: which entities, queries or migrations use it, and what should change or be indexed?".into());
    Some(lines.join("\n"))
}

/// The panes running an agent that could take the question, by pane index.
pub(crate) fn sessions(app: &App) -> Vec<usize> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && !pane.ended())
        .map(|(index, _)| index)
        .collect()
}

fn note(app: &mut App, text: String) {
    match app.db.active_doc_mut() {
        Some(doc) => doc.note = Some(text),
        None => app.status = text,
    }
}

/// Types the question into one session and shows it.
pub(super) fn into_session(app: &mut App, index: usize) -> Task<Msg> {
    app.db.menu = None;
    let Some(text) = prompt(app) else {
        return Task::none();
    };
    match crate::app::pr_watch::insert_into_pane(app, index, &text) {
        Ok(name) => {
            app.focused = index;
            note(
                app,
                format!("Added to {name}. Press Enter there to send it."),
            );
            Task::done(Msg::SetLayout(crate::app::Layout::Focus))
        }
        Err(refusal) => {
            note(app, refusal);
            Task::none()
        }
    }
}

/// Starts launcher `index` and types the question once it is running.
pub(super) fn into_new(app: &mut App, index: usize) -> Task<Msg> {
    app.db.menu = None;
    let (Some(text), true) = (prompt(app), index < LAUNCHERS.len()) else {
        return Task::none();
    };
    crate::app::worktree_flow::start_unsent(app, index, text);
    Task::done(Msg::SetLayout(crate::app::Layout::Focus))
}

/// The button: one open session takes the question, otherwise a list is offered.
pub(super) fn ask(app: &mut App) -> Task<Msg> {
    let Some((_, table)) = picked(app) else {
        app.status = "Pick a table first.".into();
        return Task::none();
    };
    if prompt(app).is_none() {
        let text = format!("Could not read the columns of {table}.");
        note(app, text);
        return Task::none();
    }
    match sessions(app)[..] {
        [only] => into_session(app, only),
        _ => {
            app.db.menu = Some(DbMenu::Agent);
            Task::none()
        }
    }
}
