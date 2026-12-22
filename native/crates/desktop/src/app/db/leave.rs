//! What would be lost by leaving: the unsaved rows of each table.

use super::grid_update::commit;
use super::DbState;

impl DbState {
    /// Keeps what is being typed in every open cell; a refused value stays in its cell.
    pub(crate) fn hold_cells(&mut self) {
        self.docs.iter_mut().for_each(|doc| {
            commit(doc);
        });
    }

    /// How many rows have unsaved changes on any open tab.
    pub fn pending_changes(&self) -> usize {
        self.docs.iter().map(super::Doc::unsaved).sum()
    }

    /// "2 changes to Customers and 1 change to Orders"; empty when nothing is unsaved.
    pub fn unsaved_words(&self) -> String {
        let mut tables: Vec<(String, usize)> = Vec::new();
        for doc in &self.docs {
            let (name, count) = (doc.table_name(), doc.unsaved());
            if count == 0 {
                continue;
            }
            match tables.iter_mut().find(|(table, _)| *table == name) {
                Some((_, total)) => *total += count,
                None => tables.push((name, count)),
            }
        }
        let parts: Vec<String> = tables
            .iter()
            .map(|(table, count)| changes_to(*count, table))
            .collect();
        match parts.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => parts.concat(),
        }
    }
}

/// "1 change to Customers".
pub(crate) fn changes_to(count: usize, table: &str) -> String {
    let noun = if count == 1 { "change" } else { "changes" };
    format!("{count} {noun} to {table}")
}
