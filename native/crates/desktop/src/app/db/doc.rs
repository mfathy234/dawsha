//! One tab of the workspace: a table being browsed or a query being written, with its grid.

use dawsha_db::{
    edit_apply::{EditColumn, EditInfo},
    edit_model::EditModel,
    grid::{cell_text, column_widths, compare_cells, last_wants},
    types::{DbCell, QueryResult},
};
use iced::widget::text_editor;
use std::sync::Arc;

/// Rows or columns of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The rows.
    #[default]
    Data,
    /// The columns.
    Columns,
}

/// What a document is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocKind {
    /// A table's first rows.
    Table { schema: String, table: String },
    /// A query tab.
    Query { number: u64 },
}

/// A failed statement or load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocError {
    /// What did not happen.
    pub title: &'static str,
    /// The server's words.
    pub message: String,
}

/// The cell being edited.
#[derive(Debug)]
pub struct CellEdit {
    /// Row id.
    pub row: usize,
    /// Column.
    pub column: usize,
    /// The typed text.
    pub content: text_editor::Content,
    /// Why the text was refused.
    pub error: Option<String>,
}

/// A column edge being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resize {
    /// The column.
    pub column: usize,
    /// Pointer position when the drag began.
    pub from: Option<f32>,
    /// Width when the drag began.
    pub width: f32,
}

/// How a grid is shown: widths, sort, filter, scroll and the picked cell.
#[derive(Debug, Default)]
pub struct Grid {
    /// Column widths.
    pub widths: Vec<f32>,
    /// The width at which the last column shows its values whole; 0 once the person set its width.
    pub last_wants: f32,
    /// What the last column got of the free room beside it when it was last drawn.
    pub stretched: std::cell::Cell<f32>,
    /// Sorted column and whether ascending.
    pub sort: Option<(usize, bool)>,
    /// Filter text.
    pub filter: String,
    /// Row ids in shown order.
    pub order: Vec<usize>,
    /// Horizontal and vertical scroll.
    pub scroll: (f32, f32),
    /// Picked row id and column.
    pub picked: Option<(usize, usize)>,
    /// The cell being edited.
    pub editing: Option<CellEdit>,
    /// Row under the pointer.
    pub hover: Option<usize>,
    /// Column edge being dragged.
    pub resizing: Option<Resize>,
    /// Row ids selected by their numbers.
    pub selected: Vec<usize>,
    /// The row a Shift press selects from.
    pub anchor: Option<usize>,
}

/// The room a header needs for its name, type and key mark, as the released grid counts it.
fn header_width(name: &str, type_chars: usize, key: bool) -> f32 {
    let marks = if key { 34.0 } else { 0.0 };
    let pixels = |chars: usize, each: f32| f32::from(u16::try_from(chars).unwrap_or(200)) * each;
    if type_chars == 0 && !key {
        return 0.0;
    }
    pixels(name.chars().count(), 8.0) + pixels(type_chars, 7.0) + marks + 44.0
}

/// One open document.
#[derive(Debug)]
pub struct Doc {
    /// Stable id.
    pub id: u64,
    /// Connection the document belongs to.
    pub connection: String,
    /// SQL Server database it was opened on.
    pub catalog: String,
    /// Table or query.
    pub kind: DocKind,
    /// A name given to a query tab in place of its number.
    pub label: Option<String>,
    /// The statement an agent put in this tab, as it wrote it.
    pub agent_wrote: Option<String>,
    /// A preview tab is replaced by the next table until it is kept.
    pub keep: bool,
    /// How far down the SQL editor is scrolled.
    pub editor_scroll: f32,
    /// The SQL of a query document.
    pub editor: text_editor::Content,
    /// Loaded rows.
    pub result: Option<Arc<QueryResult>>,
    /// The statement that produced a query's rows; saving runs it again.
    pub ran: String,
    /// Table columns.
    pub info: Option<EditInfo>,
    /// Redis key kind and lifetime, when this tab shows a key.
    pub redis: Option<dawsha_db::redis_edit::RedisKeyInfo>,
    /// Pending changes, when the rows can be edited.
    pub edits: Option<EditModel>,
    /// Whether this document was loaded while its connection was read only.
    pub read_only: bool,
    /// The SQL preview of the pending changes.
    pub previews: Vec<(String, bool)>,
    /// Why the rows cannot be edited, when that is worth saying.
    pub notice: Option<String>,
    /// Execution plan.
    pub plan: Option<String>,
    /// Failed statement or load.
    pub error: Option<DocError>,
    /// The request this document is waiting for.
    pub running: Option<u64>,
    /// Whether changes are being saved.
    pub saving: bool,
    /// Why the last save was refused.
    pub save_error: Option<String>,
    /// A short message on the status line.
    pub note: Option<String>,
    /// The counts and time on the status line.
    pub summary: String,
    /// Rows or columns.
    pub mode: Mode,
    /// The grid.
    pub grid: Grid,
    /// Whether a row's number selects it: only in the pane beside the terminals.
    pub selecting: bool,
    /// When the shown rows were read.
    pub read_at: Option<std::time::Instant>,
}

impl Doc {
    fn new(id: u64, connection: &str, catalog: &str, kind: DocKind, sql: &str) -> Self {
        Self {
            id,
            connection: connection.to_owned(),
            catalog: catalog.to_owned(),
            keep: matches!(kind, DocKind::Query { .. }),
            kind,
            label: None,
            agent_wrote: None,
            editor: text_editor::Content::with_text(sql),
            editor_scroll: 0.0,
            result: None,
            ran: String::new(),
            info: None,
            redis: None,
            edits: None,
            read_only: false,
            previews: Vec::new(),
            notice: None,
            plan: None,
            error: None,
            running: None,
            saving: false,
            save_error: None,
            note: None,
            summary: String::new(),
            mode: Mode::Data,
            grid: Grid::default(),
            selecting: false,
            read_at: None,
        }
    }

    /// A query document.
    pub fn query(id: u64, connection: &str, catalog: &str, number: u64, sql: &str) -> Self {
        let mut doc = Self::new(id, connection, catalog, DocKind::Query { number }, sql);
        doc.summary = crate::shortcuts::shown("Press Ctrl+Enter to run.");
        doc
    }

    /// A table document.
    pub fn table(id: u64, connection: &str, catalog: &str, schema: &str, table: &str) -> Self {
        let kind = DocKind::Table {
            schema: schema.to_owned(),
            table: table.to_owned(),
        };
        Self::new(id, connection, catalog, kind, "")
    }

    /// Whether this is the tab of that table.
    pub fn is_table(&self, schema: &str, table: &str, catalog: &str) -> bool {
        self.catalog == catalog
            && matches!(&self.kind, DocKind::Table { schema: s, table: t } if s == schema && t == table)
    }

    /// The tab's title, as Dawsha 1 writes it.
    pub fn title(&self, engine: &str) -> String {
        let name = match &self.kind {
            DocKind::Query { number } => self
                .label
                .clone()
                .unwrap_or_else(|| format!("Query {number}")),
            DocKind::Table { schema, table } => {
                if engine == "sqlite"
                    || engine == "mongodb"
                    || engine == "redis"
                    || schema.is_empty()
                {
                    table.clone()
                } else {
                    format!("{schema}.{table}")
                }
            }
        };
        if super::pick::per_database(engine) && !self.catalog.is_empty() {
            format!("{name} · {}", self.catalog)
        } else {
            name
        }
    }

    /// How many rows have unsaved changes.
    pub fn pending(&self) -> usize {
        self.edits.as_ref().map_or(0, EditModel::count)
    }

    /// Rows with unsaved changes, counting a refused value still in its cell.
    pub fn unsaved(&self) -> usize {
        let refused = self.grid.editing.as_ref().filter(|c| c.error.is_some());
        let apart = refused.is_some_and(|cell| {
            self.edits.as_ref().is_some_and(|edits| {
                !edits.is_new(cell.row)
                    && !edits.is_gone(cell.row)
                    && !(0..self.grid.widths.len()).any(|c| edits.is_changed(cell.row, c))
            })
        });
        self.pending() + usize::from(apart)
    }

    /// The table the pending changes would be written to.
    pub fn table_name(&self) -> String {
        match (&self.edits, &self.kind) {
            (Some(edits), _) => edits.info().table.clone(),
            (None, DocKind::Table { table, .. }) => table.clone(),
            (None, DocKind::Query { number }) => format!("Query {number}"),
        }
    }

    /// The table column behind a result column, and whether it is part of the key.
    pub fn column_meta(&self, index: usize) -> Option<(&EditColumn, bool)> {
        if let Some(edits) = &self.edits {
            return edits.column(index).map(|c| (c, edits.is_key(index)));
        }
        let info = self.info.as_ref()?;
        let name = self.result.as_deref()?.columns.get(index)?;
        let column = info.columns.iter().find(|c| &c.name == name)?;
        Some((column, info.key.contains(name)))
    }

    /// Sizes the columns again for what their headers now show.
    pub fn fit_columns(&mut self) {
        let Some(result) = self.result.clone() else {
            return;
        };
        let marks: Vec<(usize, bool)> = (0..result.columns.len())
            .map(|index| {
                self.column_meta(index).map_or((0, false), |(column, key)| {
                    (column.type_name.chars().count(), key)
                })
            })
            .collect();
        self.grid.last_wants = last_wants(&result.columns, &result.rows);
        let widths = column_widths(&result.columns, &result.rows, &[]);
        self.grid.widths = widths
            .into_iter()
            .zip(&result.columns)
            .zip(marks)
            .map(|((width, name), (type_chars, key))| {
                width.max(header_width(name, type_chars, key))
            })
            .collect();
    }

    /// Takes new rows, dropping everything that belonged to the old ones.
    pub fn set_result(&mut self, result: QueryResult) {
        self.grid = Grid {
            filter: std::mem::take(&mut self.grid.filter),
            ..Grid::default()
        };
        self.result = Some(Arc::new(result));
        self.redis = None;
        self.read_at = Some(std::time::Instant::now());
        self.edits = None;
        self.previews.clear();
        self.notice = None;
        self.plan = None;
        self.error = None;
        self.save_error = None;
        self.fit_columns();
        self.arrange();
    }

    /// Drops rows, plan and edits, for a statement that did not run.
    pub fn fail(&mut self, title: &'static str, message: String) {
        self.result = None;
        self.edits = None;
        self.previews.clear();
        self.notice = None;
        self.plan = None;
        self.grid = Grid::default();
        self.error = Some(DocError { title, message });
    }

    /// The loaded rows.
    pub fn rows(&self) -> &[Vec<DbCell>] {
        self.result.as_deref().map_or(&[], |r| r.rows.as_slice())
    }

    /// The value a cell shows.
    pub fn value(&self, row: usize, column: usize) -> DbCell {
        match &self.edits {
            Some(edits) => edits.value(self.rows(), row, column),
            None => self
                .rows()
                .get(row)
                .and_then(|r| r.get(column))
                .cloned()
                .unwrap_or(DbCell::Null),
        }
    }

    /// Works out which rows are shown and in what order; new rows stay at the end.
    pub fn arrange(&mut self) {
        let needle = self.grid.filter.trim().to_lowercase();
        let rows = self
            .result
            .as_deref()
            .map_or(&[][..], |r| r.rows.as_slice());
        let mut order: Vec<usize> = (0..rows.len())
            .filter(|at| {
                needle.is_empty()
                    || rows[*at]
                        .iter()
                        .any(|cell| cell_text(cell).to_lowercase().contains(&needle))
            })
            .collect();
        if let Some((column, ascending)) = self.grid.sort {
            order.sort_by(|a, b| {
                let null = DbCell::Null;
                let left = rows[*a].get(column).unwrap_or(&null);
                let right = rows[*b].get(column).unwrap_or(&null);
                let found = compare_cells(left, right);
                if ascending {
                    found
                } else {
                    found.reverse()
                }
            });
        }
        if let Some(edits) = &self.edits {
            order.extend(edits.new_rows());
        }
        self.grid.selected.retain(|row| order.contains(row));
        self.grid.order = order;
    }

    /// The selected rows in the order shown.
    pub fn selected_rows(&self) -> Vec<usize> {
        let picked = &self.grid.selected;
        self.grid
            .order
            .iter()
            .copied()
            .filter(|row| picked.contains(row))
            .collect()
    }

    /// Rows, their order and the columns as they are on screen, for copying and exporting.
    pub fn shown(&self) -> Option<(Vec<String>, Vec<Vec<DbCell>>)> {
        let result = self.result.as_deref()?;
        let rows = self
            .grid
            .order
            .iter()
            .map(|row| {
                (0..result.columns.len())
                    .map(|column| self.value(*row, column))
                    .collect()
            })
            .collect();
        Some((result.columns.clone(), rows))
    }

    /// Writes the SQL preview again after the pending changes moved.
    pub fn refresh_previews(&mut self) {
        let rows = self
            .result
            .as_deref()
            .map_or(&[][..], |r| r.rows.as_slice());
        self.previews = self
            .edits
            .as_ref()
            .map_or_else(Vec::new, |edits| edits.previews(rows));
    }
}
