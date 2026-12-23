//! Reading the last reply and the typed prompt off terminal rows, as the released app does.

use dawsha_core::message::HistoryRow;

const RULE_CHARS: [char; 3] = ['─', '━', '═'];
const BORDERS: [char; 2] = ['│', '┃'];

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

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.chars().count() >= 4 && line.chars().all(|c| RULE_CHARS.contains(&c))
}

fn marker(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if !matches!(first, '>' | '❯' | '›' | '!' | '*' | '▌') {
        return None;
    }
    let rest = chars.as_str();
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

fn boxed(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix(BORDERS)
        .and_then(|rest| rest.strip_suffix(BORDERS))
}

fn assemble(rows: &[(String, usize)], cols: usize) -> Option<String> {
    let mut out = String::new();
    for (i, (text, _)) in rows.iter().enumerate() {
        if i > 0 {
            let room = cols.saturating_sub(rows[i - 1].1);
            let word = text.split_whitespace().next().unwrap_or_default();
            if room > 0 {
                out.push(if !word.is_empty() && word.chars().count() + 1 > room {
                    ' '
                } else {
                    '\n'
                });
            }
        }
        out.push_str(text);
    }
    let out = out.trim_end().to_string();
    (!out.is_empty()).then_some(out)
}

fn in_box(lines: &[String]) -> Option<String> {
    let mut end = lines.len();
    while end > 0 {
        if boxed(&lines[end - 1]).is_none() {
            end -= 1;
            continue;
        }
        let mut start = end - 1;
        while start > 0 && boxed(&lines[start - 1]).is_some() {
            start -= 1;
        }
        let head = boxed(&lines[start]).unwrap_or_default().trim();
        if marker(head).is_some() {
            let rows: Vec<(String, usize)> = lines[start..end]
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let inner = boxed(line).unwrap_or_default();
                    let used = inner.trim_end().chars().count() + 1;
                    let text = inner.trim();
                    let text = if i == 0 {
                        marker(text).unwrap_or(text)
                    } else {
                        text
                    };
                    (
                        text.to_string(),
                        used + lines[start].chars().count() - inner.chars().count(),
                    )
                })
                .collect();
            return assemble(&rows, lines[start].chars().count());
        }
        end = start;
    }
    None
}

fn open_composer(lines: &[String], cols: usize) -> Option<String> {
    for i in (0..lines.len()).rev() {
        let text = lines[i].trim_end();
        let ruled = i > 0 && is_rule(&lines[i - 1]);
        let Some(first) = marker(text) else { continue };
        if !ruled && !text.starts_with(['›', '▌']) {
            continue;
        }
        let mut rows = vec![(first.to_string(), text.chars().count())];
        for raw in lines[i + 1..].iter().map(|line| line.trim_end()) {
            if raw.is_empty() || is_rule(raw) || !raw.starts_with("  ") {
                break;
            }
            rows.push((raw.trim_start().to_string(), raw.chars().count()));
        }
        return assemble(&rows, cols);
    }
    None
}

/// What stands typed in the agent's input box on this screen.
pub fn prompt(lines: &[String], cols: usize) -> Option<String> {
    in_box(lines).or_else(|| open_composer(lines, cols))
}
