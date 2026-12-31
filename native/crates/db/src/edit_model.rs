//! The pending edits of one grid, held apart from its rows until Save.
//!
//! Rows are named by a stable id: a loaded row by its index in the result, a new row by a
//! number past the last loaded one, so sorting and filtering never confuse two rows.
use crate::edit_apply::{EditColumn, EditInfo, Engine};
use crate::edit_parse::parse_cell;
use crate::redis_edit::RedisKind;
use crate::types::{DbCell, MAX_CELL_CHARS};
use std::collections::{BTreeMap, BTreeSet};

mod redis_report;
mod report;
mod same;

use same::same;

/// The rows a model was built over.
pub type Rows = [Vec<DbCell>];

/// Pending updates, inserts and deletes of one table.
#[derive(Debug, Clone)]
pub struct EditModel {
    engine: Dialect,
    info: EditInfo,
    columns: Vec<String>,
    base: usize,
    next_new: usize,
    edits: BTreeMap<usize, BTreeMap<usize, DbCell>>,
    fresh: BTreeMap<usize, BTreeMap<usize, DbCell>>,
    gone: BTreeSet<usize>,
    failed: BTreeSet<usize>,
}

#[derive(Debug, Clone)]
enum Dialect {
    Sql(Engine),
    Redis(RedisKind),
}

/// Whether a cell was sent only in part, so it must never be written back or used as a key.
pub fn is_cut(cell: &DbCell) -> bool {
    cell.as_str().is_some_and(|text| {
        text.starts_with("<cut text>")
            || text.chars().count() >= MAX_CELL_CHARS
            || (text.starts_with("<binary ") && text.ends_with(" bytes>"))
    })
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
        let twice = columns.iter().enumerate().any(|(at, name)| {
            info.columns.iter().any(|c| &c.name == name)
                && columns
                    .get(..at)
                    .is_some_and(|before| before.contains(name))
        });
        if twice {
            return Err("A column of the table appears twice in this result, so Dawsha cannot tell which copy you mean. Select each column once.".into());
        }
        let missing: Vec<&str> = info
            .key
            .iter()
            .filter(|name| !columns.contains(name))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            let them = if missing.len() == 1 { "it" } else { "them" };
            return Err(format!(
                "The result leaves out {}, the key that tells rows apart. Add {them} to the SELECT, or open the table itself.",
                missing.join(", ")
            ));
        }
        Ok(Self {
            engine: Dialect::Sql(engine),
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

    /// Builds an editable model for one Redis key.
    pub fn redis(info: EditInfo, columns: &[String], rows: usize) -> Result<Self, String> {
        if let Some(reason) = &info.reason {
            return Err(reason.clone());
        }
        let kind = info
            .columns
            .first()
            .map(|column| RedisKind::from_name(&column.type_name))
            .ok_or("This Redis key cannot be edited here.")?;
        if matches!(&kind, RedisKind::Stream | RedisKind::Other(_)) {
            return Err("This Redis key cannot be edited here.".into());
        }
        if info.key.is_empty() {
            return Err("This Redis key has no editable fields.".into());
        }
        Ok(Self {
            engine: Dialect::Redis(kind),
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

    /// Whether new rows can be added for this value type.
    pub fn adds_rows(&self) -> bool {
        !matches!(
            &self.engine,
            Dialect::Redis(RedisKind::String | RedisKind::Stream | RedisKind::Other(_))
        )
    }
    /// Whether loaded rows can be deleted for this value type.
    pub fn deletes_rows(&self) -> bool {
        self.adds_rows()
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
        if matches!(&self.engine, Dialect::Redis(RedisKind::String)) {
            return false;
        }
        if matches!(&self.engine, Dialect::Redis(_)) {
            return column == 0;
        }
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
            return Some(
                "This column is computed by the query, so it has no cell of its own to change."
                    .into(),
            );
        };
        if info.kind == "other" {
            return Some(format!(
                "{} is a {} column, which cannot be edited here.",
                info.name, info.type_name
            ));
        }
        if let Some(reason) = self.redis_locked_column(row, column) {
            return Some(reason);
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

    fn redis_locked_column(&self, row: usize, column: usize) -> Option<String> {
        if column != 0
            || row >= self.base
            || matches!(&self.engine, Dialect::Redis(RedisKind::String))
        {
            return None;
        }
        let Dialect::Redis(kind) = &self.engine else {
            return None;
        };
        let reason = match kind {
            RedisKind::List => "The position is set by the list.",
            RedisKind::Set | RedisKind::SortedSet => {
                "A member cannot be changed here. Delete it and add a new one."
            }
            _ => "A field's name cannot be changed here. Delete it and add a new one.",
        };
        Some(reason.into())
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
            // SQLite calls a key column nullable, but a row's key is never left empty.
            let need = if self.info.key.contains(&info.name) {
                "key"
            } else if info.nullable {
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
        let value = match &self.engine {
            Dialect::Sql(engine) => parse_cell(*engine, info, text)?,
            Dialect::Redis(RedisKind::SortedSet) if info.kind == "float" => {
                let number = text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or("Enter a valid score.")?;
                score_cell(number)
            }
            Dialect::Redis(_) if text.chars().count() > crate::edit_parse::MAX_EDIT_TEXT => {
                return Err("This value is too long to save from here.".into());
            }
            Dialect::Redis(_) => DbCell::String(text.to_owned()),
        };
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
        if !self.adds_rows() {
            return self.next_new;
        }
        let id = self.next_new;
        self.next_new = id.saturating_add(1);
        self.fresh.insert(id, BTreeMap::new());
        id
    }

    /// Marks a loaded row for deletion, or drops a new one.
    pub fn delete(&mut self, row: usize) {
        if !self.deletes_rows() {
            return;
        }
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
}

fn score_cell(number: f64) -> DbCell {
    number
        .to_string()
        .parse::<i64>()
        .map_or_else(|_| DbCell::from(number), DbCell::from)
}
