//! The pending edits of one grid, held apart from its rows until Save.
//!
//! Rows are named by a stable id: a loaded row by its index in the result, a new row by a
//! number past the last loaded one, so sorting and filtering never confuse two rows.
use crate::edit_apply::{build_statements, Change, EditColumn, EditInfo, Engine};
use crate::edit_parse::{parse_cell, preview_statement};
use crate::grid::cell_text;
use crate::types::{DbCell, MAX_CELL_CHARS};
use std::collections::{BTreeMap, BTreeSet};

/// The rows a model was built over.
pub type Rows = [Vec<DbCell>];

/// Pending updates, inserts and deletes of one table.
#[derive(Debug, Clone)]
pub struct EditModel {
    engine: Engine,
    info: EditInfo,
    columns: Vec<String>,
    base: usize,
    next_new: usize,
    edits: BTreeMap<usize, BTreeMap<usize, DbCell>>,
    fresh: BTreeMap<usize, BTreeMap<usize, DbCell>>,
    gone: BTreeSet<usize>,
    failed: BTreeSet<usize>,
}

/// Whether a cell was sent only in part, so it must never be written back or used as a key.
pub fn is_cut(cell: &DbCell) -> bool {
    cell.as_str().is_some_and(|text| {
        text.chars().count() >= MAX_CELL_CHARS
            || (text.starts_with("<binary ") && text.ends_with(" bytes>"))
    })
}

fn same(kind: &str, a: &DbCell, b: &DbCell) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    match kind {
        "bool" => {
            let truthy = |v: &DbCell| matches!(cell_text(v).as_str(), "true" | "1");
            truthy(a) == truthy(b)
        }
        "int" | "decimal" | "float" => {
            let n = |v: &DbCell| cell_text(v).parse::<f64>().ok();
            n(a).is_some() && n(a) == n(b)
        }
        _ => cell_text(a) == cell_text(b),
    }
}

impl EditModel {
    /// A model over a result of `columns` and `rows` loaded rows, or why it cannot be edited.
    pub fn new(
        engine: Engine,
        info: EditInfo,
        columns: &[String],
        rows: usize,
    ) -> Result<Self, String> {
        if info.key.is_empty() {
            return Err(info
                .reason
                .clone()
                .unwrap_or_else(|| format!("{} has no primary key or unique key.", info.table)));
        }
        if let Some(missing) = info.key.iter().find(|name| !columns.contains(name)) {
            return Err(format!(
                "The result leaves out {missing}, the key that tells rows apart."
            ));
        }
        Ok(Self {
            engine,
            info,
            columns: columns.to_vec(),
            base: rows,
            next_new: rows,
            edits: BTreeMap::new(),
            fresh: BTreeMap::new(),
            gone: BTreeSet::new(),
            failed: BTreeSet::new(),
        })
    }

    /// The table's metadata.
    pub fn info(&self) -> &EditInfo {
        &self.info
    }

    /// The table column behind a result column.
    pub fn column(&self, column: usize) -> Option<&EditColumn> {
        let name = self.columns.get(column)?;
        self.info.columns.iter().find(|c| &c.name == name)
    }

    /// Whether a result column is part of the key.
    pub fn is_key(&self, column: usize) -> bool {
        self.columns
            .get(column)
            .is_some_and(|name| self.info.key.contains(name))
    }

    /// Whether the row is a new one.
    pub fn is_new(&self, row: usize) -> bool {
        self.fresh.contains_key(&row)
    }

    /// Whether the row is marked for deletion.
    pub fn is_gone(&self, row: usize) -> bool {
        self.gone.contains(&row)
    }

    /// Whether the cell holds an unsaved value.
    pub fn is_changed(&self, row: usize, column: usize) -> bool {
        self.pending(row).is_some_and(|m| m.contains_key(&column))
    }

    /// Whether the last save was refused for this row.
    pub fn is_failed(&self, row: usize) -> bool {
        self.failed.contains(&row)
    }

    fn pending(&self, row: usize) -> Option<&BTreeMap<usize, DbCell>> {
        self.fresh.get(&row).or_else(|| self.edits.get(&row))
    }

    /// The new rows, in the order they were added.
    pub fn new_rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.fresh.keys().copied()
    }

    /// The value a cell shows: the pending one, else the loaded one.
    pub fn value(&self, rows: &Rows, row: usize, column: usize) -> DbCell {
        self.pending(row)
            .and_then(|m| m.get(&column))
            .or_else(|| rows.get(row).and_then(|r| r.get(column)))
            .cloned()
            .unwrap_or(DbCell::Null)
    }

    /// What an unset cell of a new row shows: the database fills it in.
    pub fn placeholder(&self, row: usize, column: usize) -> Option<&'static str> {
        if !self
            .fresh
            .get(&row)
            .is_some_and(|m| !m.contains_key(&column))
        {
            return None;
        }
        let info = self.column(column)?;
        if info.auto {
            Some("(auto)")
        } else {
            info.has_default.then_some("default")
        }
    }

    /// Why a cell cannot be edited, or `None` when it can.
    pub fn blocked(&self, rows: &Rows, row: usize, column: usize) -> Option<String> {
        let Some(info) = self.column(column) else {
            return Some("This column has no cell of its own to change.".into());
        };
        if info.kind == "other" {
            return Some(format!(
                "{} is a {} column, which cannot be edited here.",
                info.name, info.type_name
            ));
        }
        if info.read_only {
            return Some(format!(
                "{} is generated by the database, so it is not editable.",
                info.name
            ));
        }
        if self.gone.contains(&row) {
            return Some("This row is marked for deletion. Undo that to edit it.".into());
        }
        if row < self.base {
            if rows
                .get(row)
                .and_then(|r| r.get(column))
                .is_some_and(is_cut)
            {
                return Some(format!(
                    "{} is longer than Dawsha loaded, so editing it here would cut it. Edit it in a query instead.",
                    info.name
                ));
            }
            if self.key_of(rows, row).is_none() {
                return Some(
                    "This row has no usable key value, so a change could not be tied to it.".into(),
                );
            }
        }
        None
    }

    fn key_of(&self, rows: &Rows, row: usize) -> Option<BTreeMap<String, DbCell>> {
        let values = rows.get(row)?;
        self.info
            .key
            .iter()
            .map(|name| {
                let at = self.columns.iter().position(|c| c == name)?;
                let value = values.get(at)?;
                (!value.is_null() && !is_cut(value)).then(|| (name.clone(), value.clone()))
            })
            .collect()
    }

    /// The type line under an edit box.
    pub fn hint(&self, column: usize) -> String {
        self.column(column).map_or_else(String::new, |info| {
            let need = if info.nullable {
                "nullable"
            } else {
                "required"
            };
            format!("{}, {need}", info.type_name.to_uppercase())
        })
    }

    /// Parses typed text into a cell, or says why it was refused.
    pub fn commit(
        &mut self,
        rows: &Rows,
        row: usize,
        column: usize,
        text: &str,
    ) -> Result<(), String> {
        if let Some(reason) = self.blocked(rows, row, column) {
            return Err(reason);
        }
        let info = self
            .column(column)
            .ok_or_else(|| "This column cannot be edited.".to_owned())?;
        let value = parse_cell(self.engine, info, text)?;
        self.set(rows, row, column, value);
        Ok(())
    }

    /// Sets a cell to NULL, or says why the column refuses it.
    pub fn set_null(&mut self, rows: &Rows, row: usize, column: usize) -> Result<(), String> {
        if let Some(reason) = self.blocked(rows, row, column) {
            return Err(reason);
        }
        match self.column(column) {
            Some(info) if info.nullable => {
                self.set(rows, row, column, DbCell::Null);
                Ok(())
            }
            info => Err(format!(
                "{} cannot be NULL. The column is NOT NULL.",
                info.map_or("This column", |c| c.name.as_str())
            )),
        }
    }

    fn set(&mut self, rows: &Rows, row: usize, column: usize, value: DbCell) {
        self.failed.remove(&row);
        if let Some(fresh) = self.fresh.get_mut(&row) {
            fresh.insert(column, value);
            return;
        }
        let kind = self
            .column(column)
            .map(|c| c.kind.clone())
            .unwrap_or_default();
        let original = rows
            .get(row)
            .and_then(|r| r.get(column))
            .cloned()
            .unwrap_or(DbCell::Null);
        let pending = self.edits.entry(row).or_default();
        if same(&kind, &value, &original) {
            pending.remove(&column);
        } else {
            pending.insert(column, value);
        }
        if pending.is_empty() {
            self.edits.remove(&row);
        }
    }

    /// Adds an empty new row and returns its id.
    pub fn add_row(&mut self) -> usize {
        let id = self.next_new;
        self.next_new = id.saturating_add(1);
        self.fresh.insert(id, BTreeMap::new());
        id
    }

    /// Marks a loaded row for deletion, or drops a new one.
    pub fn delete(&mut self, row: usize) {
        self.failed.remove(&row);
        if self.fresh.remove(&row).is_none() && row < self.base {
            self.edits.remove(&row);
            self.gone.insert(row);
        }
    }

    /// Takes back a delete.
    pub fn undo_delete(&mut self, row: usize) {
        self.gone.remove(&row);
    }

    /// Drops every pending change.
    pub fn discard(&mut self) {
        self.edits.clear();
        self.fresh.clear();
        self.gone.clear();
        self.failed.clear();
    }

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
            .map(
                |(_, change)| match preview_statement(self.engine, &self.info, change) {
                    Ok(sql) => (sql, true),
                    Err(error) => (format!("-- {error}"), false),
                },
            )
            .collect()
    }

    /// Checks every change the way the server will; marks and describes the first bad one.
    pub fn problem(&mut self, rows: &Rows) -> Option<String> {
        for (row, change) in self.changes(rows) {
            if let Err(error) =
                build_statements(self.engine, &self.info, std::slice::from_ref(&change))
            {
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
