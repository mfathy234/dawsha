//! What the pending edits amount to: the counts, the statements, the refusals and row names.
use super::{is_cut, Dialect, EditModel, Rows};
use crate::edit_apply::{build_statements, Change};
use crate::edit_parse::preview_statement;
use crate::grid::cell_text;
use crate::redis_edit::RedisKind;
use crate::types::DbCell;
use std::collections::BTreeMap;

impl EditModel {
    /// How many rows have something pending.
    pub fn count(&self) -> usize {
        self.edits.len() + self.fresh.len() + self.gone.len()
    }

    /// "2 edits, 1 new row, 1 delete".
    pub fn summary(&self) -> String {
        let plural = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        let cells = self.edits.values().map(BTreeMap::len).sum();
        [
            plural(cells, "edit", "edits"),
            plural(self.fresh.len(), "new row", "new rows"),
            plural(self.gone.len(), "delete", "deletes"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }

    fn named(&self, values: &BTreeMap<usize, DbCell>) -> BTreeMap<String, DbCell> {
        values
            .iter()
            .filter_map(|(at, v)| Some((self.columns.get(*at)?.clone(), v.clone())))
            .collect()
    }

    /// Updates, then inserts, then deletes, each with the row it came from.
    pub fn changes(&self, rows: &Rows) -> Vec<(usize, Change)> {
        let updates = self.edits.iter().filter_map(|(row, values)| {
            let key = self.key_of(rows, *row)?;
            let set = self.named(values);
            Some((*row, Change::Update { key, set }))
        });
        let inserts = self.fresh.iter().map(|(row, values)| {
            let values = self.named(values);
            (*row, Change::Insert { values })
        });
        let deletes = self.gone.iter().filter_map(|row| {
            let key = self.key_of(rows, *row)?;
            Some((*row, Change::Delete { key }))
        });
        updates.chain(inserts).chain(deletes).collect()
    }

    /// What will run, written out; a change that cannot be built shows why and `false`.
    pub fn previews(&self, rows: &Rows) -> Vec<(String, bool)> {
        self.changes(rows)
            .iter()
            .map(|(_, change)| match &self.engine {
                Dialect::Sql(engine) => match preview_statement(*engine, &self.info, change) {
                    Ok(sql) => (sql, true),
                    Err(error) => (format!("-- {error}"), false),
                },
                Dialect::Redis(kind) => {
                    super::redis_report::preview(kind, &self.info.table, change)
                }
            })
            .collect()
    }

    /// Checks every change the way the server will; marks and describes the first bad one.
    pub fn problem(&mut self, rows: &Rows) -> Option<String> {
        let changes = self.changes(rows);
        if let Dialect::Redis(kind) = &self.engine {
            for row in self.gone.iter().copied() {
                if rows
                    .get(row)
                    .is_some_and(|loaded| loaded.iter().any(is_cut))
                {
                    self.failed.insert(row);
                    return Some("This loaded value is cut or binary, so it cannot be deleted here. Edit it in a query instead.".into());
                }
            }
            if let Some((row, problem)) = super::redis_report::problem(kind, rows, &changes) {
                self.failed.insert(row);
                return Some(problem);
            }
        }
        for (row, change) in changes {
            let problem = match &self.engine {
                Dialect::Sql(engine) => {
                    build_statements(*engine, &self.info, std::slice::from_ref(&change)).err()
                }
                Dialect::Redis(_) => None,
            };
            if let Some(error) = problem {
                self.failed.insert(row);
                return Some(error);
            }
        }
        None
    }

    /// Marks the row of the change the server refused.
    pub fn fail_change(&mut self, rows: &Rows, index: usize) {
        if let Some((row, _)) = self.changes(rows).get(index) {
            self.failed.insert(*row);
        }
    }

    /// A short name for a row in messages: its first piece of text, else its key.
    pub fn label(&self, rows: &Rows, row: usize) -> String {
        if let Dialect::Redis(kind) = &self.engine {
            let value = rows
                .get(row)
                .and_then(|row| row.first())
                .map(cell_text)
                .unwrap_or_default();
            return if *kind == RedisKind::List {
                format!("item {value}")
            } else {
                value
            };
        }
        let text = (0..self.columns.len())
            .filter(|column| !self.is_key(*column))
            .filter(|column| self.column(*column).is_some_and(|c| c.kind == "text"))
            .filter_map(|column| {
                let value = self.value(rows, row, column);
                value
                    .as_str()
                    .map(str::to_owned)
                    .filter(|_| !is_cut(&value))
            })
            .find(|text| !text.trim().is_empty());
        match text {
            Some(text) => text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(40)
                .collect(),
            None if self.is_new(row) => "the new row".into(),
            None => format!("row {}", self.key_text(rows, row)),
        }
    }

    /// "CustomerId 4".
    pub fn key_text(&self, rows: &Rows, row: usize) -> String {
        self.key_of(rows, row).map_or_else(String::new, |key| {
            self.info
                .key
                .iter()
                .filter_map(|name| Some(format!("{name} {}", cell_text(key.get(name)?))))
                .collect::<Vec<_>>()
                .join(", ")
        })
    }
}
