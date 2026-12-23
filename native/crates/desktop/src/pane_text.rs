//! Terminal rows as plain text, as the released app copies them.

use dawsha_core::message::HistoryRow;

fn is_shell_prompt(text: &str) -> bool {
    let line = text.trim();
    let mut chars = line.chars();
    let drive =
        chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && line[1..].starts_with(":\\");
    let windows = line.ends_with('>')
        && (drive
            || line
                .strip_prefix("PS")
                .is_some_and(|r| r.starts_with(char::is_whitespace)));
    let unix =
        line.ends_with(['$', '#', '%']) && !line.contains(char::is_whitespace) && line.len() > 1;
    windows || unix
}

/// The rows after `start` (all of them when None) as plain text, wrapped rows joined, without the
/// blank edges and the shell's own prompt.
pub fn reply(rows: &[HistoryRow], start: Option<usize>) -> String {
    let mut from = start.map_or(0, |row| row + 1);
    if start.is_some() {
        while rows.get(from).is_some_and(|row| row.wrapped) {
            from += 1;
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for row in rows.iter().skip(from) {
        match lines.last_mut() {
            Some(last) if row.wrapped => last.push_str(&row.text),
            _ => lines.push(row.text.clone()),
        }
    }
    for line in &mut lines {
        line.truncate(line.trim_end().len());
    }
    let drop_blank = |lines: &mut Vec<String>| {
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
    };
    drop_blank(&mut lines);
    if lines.last().is_some_and(|line| is_shell_prompt(line)) {
        lines.pop();
    }
    drop_blank(&mut lines);
    let lead = lines.iter().take_while(|line| line.is_empty()).count();
    lines[lead..].join("\n")
}
