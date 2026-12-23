//! Every variable of every environment side by side, as Electron's matrix. Secret values are never in it.

use serde_json::Value;
use std::collections::BTreeSet;

/// What the matrix page shows.
#[derive(Debug, Clone, Default)]
pub struct MatrixState {
    pub query: String,
    /// Only keys that are missing somewhere or differ.
    pub issues: bool,
}

#[derive(Debug, Clone)]
pub enum MatrixMsg {
    Open(bool),
    Query(String),
    Issues(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Present(String),
    Empty,
    Missing,
    Disabled(String),
    Secret,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub key: String,
    pub cells: Vec<Cell>,
    pub flagged: bool,
}

fn cell(variables: &Value, key: &str) -> Cell {
    let Some(variable) = variables
        .as_array()
        .into_iter()
        .flatten()
        .find(|variable| variable["key"] == key)
    else {
        return Cell::Missing;
    };
    let secret = variable["type"] == "secret";
    let value = ["currentValue", "sharedValue"]
        .into_iter()
        .filter_map(|field| variable[field].as_str())
        .find(|value| !value.is_empty())
        .unwrap_or("")
        .to_owned();
    if variable["enabled"] == false {
        Cell::Disabled(if secret { String::new() } else { value })
    } else if secret {
        Cell::Secret
    } else if value.is_empty() {
        Cell::Empty
    } else {
        Cell::Present(value)
    }
}

/// The column names (Globals first) and one row for each key.
pub fn build(workspace: &Value) -> (Vec<String>, Vec<Row>) {
    let mut columns = vec!["Globals".to_owned()];
    let mut sources = vec![&workspace["globals"]];
    for environment in workspace["environments"].as_array().into_iter().flatten() {
        columns.push(
            environment["name"]
                .as_str()
                .unwrap_or("Environment")
                .to_owned(),
        );
        sources.push(&environment["variables"]);
    }
    let keys: BTreeSet<(String, &str)> = sources
        .iter()
        .flat_map(|source| source.as_array().into_iter().flatten())
        .filter_map(|variable| variable["key"].as_str())
        .filter(|key| !key.is_empty())
        .map(|key| (key.to_lowercase(), key))
        .collect();
    let rows = keys
        .into_iter()
        .map(|(_, key)| {
            let cells: Vec<Cell> = sources.iter().map(|source| cell(source, key)).collect();
            let values: BTreeSet<&String> = cells
                .iter()
                .filter_map(|cell| match cell {
                    Cell::Present(value) => Some(value),
                    _ => None,
                })
                .collect();
            let covered = matches!(cells[0], Cell::Present(_) | Cell::Secret);
            let lacking =
                |cell: &Cell| matches!(cell, Cell::Missing | Cell::Empty | Cell::Disabled(_));
            let incomplete = !covered
                && if cells.len() == 1 {
                    lacking(&cells[0])
                } else {
                    cells[1..].iter().any(lacking)
                };
            Row {
                key: key.to_owned(),
                flagged: values.len() > 1 || incomplete,
                cells,
            }
        })
        .collect();
    (columns, rows)
}
