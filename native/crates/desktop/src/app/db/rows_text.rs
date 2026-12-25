//! The rows a person hands to a session, as a Markdown table that can be typed into a prompt: nothing in a cell can end
//! the line, close the table or reach the terminal as a key.

use dawsha_db::{grid::cell_text, types::DbCell};

/// Most rows handed over when none are selected.
pub const SHOWN_ROWS: usize = 50;
/// Most rows handed over when the person selected them.
pub const SELECTED_ROWS: usize = 200;
/// Most characters of one cell.
pub const CELL_CHARS: usize = 200;
/// Most characters of a name.
const NAME_CHARS: usize = 80;

/// What is handed over and where it is from.
#[derive(Debug, Clone, Copy)]
pub struct Rows<'a> {
    /// The connection's name.
    pub database: &'a str,
    /// The table, or none for a query's result.
    pub table: Option<&'a str>,
    /// The column names.
    pub columns: &'a [String],
    /// The rows handed over.
    pub rows: &'a [Vec<DbCell>],
    /// How many rows they were taken from.
    pub total: usize,
}

/// One value on one line: no control characters, no line breaks, no bare pipes, cut at `most` characters.
pub fn clean(text: &str, most: usize) -> String {
    let mut plain = String::new();
    let mut gap = false;
    for letter in text.chars() {
        if letter.is_whitespace() || letter.is_control() || unseen(letter) {
            gap = !plain.is_empty();
            continue;
        }
        if gap {
            plain.push(' ');
            gap = false;
        }
        plain.push(letter);
    }
    let cut: String = if plain.chars().count() > most {
        let kept: String = plain.chars().take(most.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    } else {
        plain
    };
    cut.replace('\\', "\\\\").replace('|', "\\|")
}

/// Marks that change how the line after them is laid out or that cannot be seen at all.
fn unseen(letter: char) -> bool {
    matches!(
        letter,
        '\u{061C}'
            | '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

fn cell(value: &DbCell) -> String {
    if value.is_null() {
        return "NULL".to_owned();
    }
    let text = clean(&cell_text(value), CELL_CHARS);
    if text.is_empty() {
        " ".to_owned()
    } else {
        text
    }
}

fn line(cells: impl Iterator<Item = String>) -> String {
    format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
}

/// "3 rows", or "first 50 of 320 rows" when not all of them are handed over.
pub fn count_words(given: usize, total: usize) -> String {
    if given < total {
        format!("first {given} of {total} rows")
    } else if given == 1 {
        "1 row".to_owned()
    } else {
        format!("{given} rows")
    }
}

/// One line saying where the rows are from, then the rows as a Markdown table.
pub fn text(rows: &Rows<'_>) -> String {
    let what = rows.table.map_or_else(
        || "a query result".to_owned(),
        |table| format!("table {}", clean(table, NAME_CHARS)),
    );
    let mut lines = vec![
        format!(
            "From the {} database, {what} ({}):",
            clean(rows.database, NAME_CHARS),
            count_words(rows.rows.len(), rows.total)
        ),
        line(rows.columns.iter().map(|name| clean(name, NAME_CHARS))),
        line(rows.columns.iter().map(|_| "---".to_owned())),
    ];
    lines.extend(rows.rows.iter().map(|row| {
        line((0..rows.columns.len()).map(|at| row.get(at).map_or_else(|| "NULL".to_owned(), cell)))
    }));
    lines.join("\n")
}
