//! Row selection in the pane and "Put in terminal": the selected rows, or the first shown ones, typed into a session's
//! prompt without sending it.

use super::rows_text::{count_words, text, Rows, SELECTED_ROWS, SHOWN_ROWS};
use super::{DbMenu, Doc, DocKind};
use crate::app::{App, Msg};
use dawsha_db::types::DbCell;
use iced::Task;

/// Selects a row by its number: with `range` every row from the last one picked to this one, else this one on or off.
pub(super) fn select(doc: &mut Doc, row: usize, range: bool) {
    let order = &doc.grid.order;
    let place = |id: usize| order.iter().position(|shown| *shown == id);
    let span = doc
        .grid
        .anchor
        .filter(|_| range)
        .and_then(|from| Some((place(from)?, place(row)?)));
    match span {
        Some((from, to)) => {
            doc.grid.selected = order[from.min(to)..=from.max(to)].to_vec();
        }
        None => {
            match doc.grid.selected.iter().position(|shown| *shown == row) {
                Some(at) => {
                    doc.grid.selected.remove(at);
                }
                None => doc.grid.selected.push(row),
            }
            doc.grid.anchor = Some(row);
        }
    }
    doc.note = None;
}

/// The rows "Put in terminal" hands over and how many they were taken from.
pub(crate) fn chosen(doc: &Doc) -> (Vec<usize>, usize) {
    let selected = doc.selected_rows();
    let (from, most) = if selected.is_empty() {
        (doc.grid.order.clone(), SHOWN_ROWS)
    } else {
        (selected, SELECTED_ROWS)
    };
    let total = from.len();
    (from.into_iter().take(most).collect(), total)
}

/// The text for the shown document, and the words that say how many rows it holds.
fn prompt(app: &App) -> Option<(String, String)> {
    let doc = app.db.active_doc()?;
    let result = doc.result.as_deref()?;
    let (rows, total) = chosen(doc);
    if rows.is_empty() || result.columns.is_empty() {
        return None;
    }
    let cells: Vec<Vec<DbCell>> = rows
        .iter()
        .map(|row| {
            (0..result.columns.len())
                .map(|column| doc.value(*row, column))
                .collect()
        })
        .collect();
    let table = match &doc.kind {
        DocKind::Table { table, .. } => Some(table.as_str()),
        DocKind::Query { .. } => None,
    };
    let words = count_words(cells.len(), total);
    let rows = Rows {
        database: app.db.connection_text("name"),
        table,
        columns: &result.columns,
        rows: &cells,
        total,
    };
    Some((text(&rows), words))
}

fn note(app: &mut App, words: String) {
    if let Some(doc) = app.db.active_doc_mut() {
        doc.note = Some(words);
    }
}

/// Types the rows into the session of pane `index`, which then has the keyboard.
pub(super) fn put_into(app: &mut App, index: usize) -> Task<Msg> {
    app.db.menu = None;
    if !super::ask::sessions(app).contains(&index) {
        note(app, "That session is no longer open.".to_owned());
        return Task::none();
    }
    let Some((text, words)) = prompt(app) else {
        note(app, "There are no rows to add.".to_owned());
        return Task::none();
    };
    match crate::app::pr_watch::insert_into_pane(app, index, &text) {
        Ok(name) => {
            let added = if words.starts_with("first") {
                format!("Added the {words} to {name}. Press Enter there to send it.")
            } else {
                format!("Added to {name}. Press Enter there to send it.")
            };
            note(app, added);
            super::beside::release_keys(app);
            crate::app::update(app, Msg::Focus(index))
        }
        Err(refusal) => {
            note(app, refusal);
            Task::none()
        }
    }
}

/// The button: one open agent session takes the rows, several are offered.
pub(super) fn put(app: &mut App) -> Task<Msg> {
    match super::ask::sessions(app)[..] {
        [] => {
            note(app, "Start an agent session to put rows in it.".to_owned());
            Task::none()
        }
        [only] => put_into(app, only),
        _ => {
            app.db.menu = Some(DbMenu::Put).filter(|menu| app.db.menu != Some(*menu));
            Task::none()
        }
    }
}
