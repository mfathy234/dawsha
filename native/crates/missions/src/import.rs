//! Reads a Markdown or plain-text plan into sections and list items. Everything here is text: nothing is executed.

use regex::Regex;
use std::sync::OnceLock;

/// What a section contributes to the plan: tasks, acceptance criteria, file paths or constraints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Work,
    Tests,
    Paths,
    Constraints,
}

/// One list item (or table row) with its wrapped lines, criteria and paths.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanItem {
    pub lines: Vec<String>,
    pub tests: Vec<String>,
    pub paths: Vec<String>,
    pub done: bool,
}

/// A heading, label or the document root. `trail` lists the section indexes from the root down to this one, itself included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    pub level: usize,
    pub kind: Kind,
    pub trail: Vec<usize>,
    pub prose: Vec<String>,
    pub items: Vec<PlanItem>,
}

/// The sections of a document (index 0 is the root) and the questions found in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPlan {
    pub sections: Vec<Section>,
    pub questions: Vec<String>,
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        fn $name() -> &'static Regex {
            static CELL: OnceLock<Regex> = OnceLock::new();
            CELL.get_or_init(|| Regex::new($text).expect("static pattern compiles"))
        }
    };
}

pattern!(list_re, r"^(\s*)((?:[-*+•‣◦▪●]|[0-9]+[.)])\s+)(.*)$");
pattern!(
    label_re,
    r"(?i)^(?:\*\*|__)?(acceptance(?: criteria| tests?| checks?)?|done when|verify|tests?|files|owned files|paths)\s*(?:\*\*|__)?:(?:\*\*|__)?\s*(.*)$"
);
pattern!(divider_re, r"^\|?\s*:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)*\|?$");
pattern!(front_matter_re, r"^---\n[\s\S]*?\n---(?:\n|$)");
pattern!(comment_re, r"<!--[\s\S]*?-->");
pattern!(quote_re, r"^\s*>\s?");
pattern!(number_prefix_re, r"^[0-9]+(?:\.[0-9]+)*[.)]?\s+");
pattern!(colon_end_re, r"\s*:$");
pattern!(
    tests_heading_re,
    r"(?i)^(acceptance( (criteria|tests?|checks?))?|success criteria|definition of done|done when|verification|exit criteria)$"
);
pattern!(
    paths_heading_re,
    r"(?i)^(files|owned files|files to (change|touch|edit)|paths|file scope)$"
);
pattern!(
    constraints_heading_re,
    r"(?i)^(what counts as success|success metrics|out of scope|not in scope|non[- ]goals?|constraints|guardrails)$"
);
pattern!(files_or_paths_re, r"(?i)files|paths");
pattern!(checkbox_re, r"^\[[ xX]\]\s*");
pattern!(checkbox_done_re, r"^\[[xX]\]");

fn is_row(trimmed: &str) -> bool {
    trimmed.len() >= 2 && trimmed.starts_with('|') && trimmed.ends_with('|')
}

/// Removes a closing run of `#` marks that follows whitespace, then trims the heading.
fn heading_text(text: &str) -> String {
    let stripped = text.trim_end_matches('#');
    let base = if stripped.len() < text.len() && stripped.ends_with(char::is_whitespace) {
        stripped.trim_end()
    } else {
        text
    };
    base.replace("**", "").replace("__", "").trim().to_string()
}

fn kind_of(heading: &str) -> Option<Kind> {
    let name = number_prefix_re().replace(heading, "");
    let name = colon_end_re().replace(&name, "");
    if tests_heading_re().is_match(&name) {
        Some(Kind::Tests)
    } else if paths_heading_re().is_match(&name) {
        Some(Kind::Paths)
    } else if constraints_heading_re().is_match(&name) {
        Some(Kind::Constraints)
    } else {
        None
    }
}

fn label_kind(name: &str) -> Kind {
    if files_or_paths_re().is_match(name) {
        Kind::Paths
    } else {
        Kind::Tests
    }
}

/// Splits a table row on unescaped pipes, unescapes `\|` and trims each cell.
pub fn cells(row: &str) -> Vec<String> {
    let inner: Vec<char> = row.chars().skip(1).collect();
    let inner = &inner[..inner.len().saturating_sub(1)];
    let mut parts: Vec<String> = vec![String::new()];
    for (i, c) in inner.iter().enumerate() {
        if *c == '|' && (i == 0 || inner[i - 1] != '\\') {
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(*c);
        }
    }
    parts
        .into_iter()
        .map(|cell| cell.replace("\\|", "|").trim().to_string())
        .collect()
}

fn unbox(text: &str) -> String {
    checkbox_re().replace(text, "").into_owned()
}

/// Strips the list marker and checkbox from a line and trims it.
pub fn plain_line(line: &str) -> String {
    let stripped = list_re().replace(line.trim(), "$3");
    unbox(stripped.trim()).trim().to_string()
}

/// Joins lines of prose, collapsing runs of blank lines to one.
pub fn prose_text(lines: &[String]) -> String {
    let mut out = lines.join("\n");
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

/// Every written line of a criteria, files or constraints section, without list markers.
pub fn section_lines(section: &Section) -> Vec<String> {
    section
        .prose
        .iter()
        .cloned()
        .chain(
            section
                .items
                .iter()
                .flat_map(|i| i.lines.iter().chain(&i.tests).chain(&i.paths).cloned()),
        )
        .map(|line| plain_line(&line))
        .filter(|line| !line.is_empty())
        .collect()
}

fn leading_ws(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

fn is_rule(trimmed: &str) -> bool {
    let Some(mark) = trimmed
        .chars()
        .next()
        .filter(|c| matches!(c, '-' | '*' | '_'))
    else {
        return false;
    };
    trimmed.ends_with(mark)
        && trimmed.chars().all(|c| c == mark || c.is_whitespace())
        && trimmed.chars().filter(|c| *c == mark).count() >= 3
}

/// `#` heading of level 1 to 6 followed by whitespace and text; returns the level and the text.
fn heading_match(trimmed: &str) -> Option<(usize, String)> {
    let level = trimmed.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &trimmed[level..];
    let body = rest.trim_start();
    if rest.len() == body.len() || body.is_empty() {
        return None;
    }
    Some((level, body.to_string()))
}

struct Reader {
    sections: Vec<Section>,
    questions: Vec<String>,
    headings: Vec<usize>,
    section: usize,
    item: Option<(usize, usize)>,
    indent: usize,
    column: usize,
    mode: Kind,
    fenced: bool,
    blank: bool,
    table: Option<Vec<String>>,
}

impl Reader {
    fn new() -> Self {
        let root = Section {
            heading: String::new(),
            level: 0,
            kind: Kind::Work,
            trail: vec![0],
            prose: vec![],
            items: vec![],
        };
        Reader {
            sections: vec![root],
            questions: vec![],
            headings: vec![],
            section: 0,
            item: None,
            indent: 0,
            column: 0,
            mode: Kind::Work,
            fenced: false,
            blank: false,
            table: None,
        }
    }

    fn open(&mut self, heading: String, level: usize, kind: Kind, parents: &[usize]) -> usize {
        let index = self.sections.len();
        let mut trail = parents.to_vec();
        trail.push(index);
        self.sections.push(Section {
            heading,
            level,
            kind,
            trail,
            prose: vec![],
            items: vec![],
        });
        self.section = index;
        self.item = None;
        index
    }

    fn start_item(&mut self, item: PlanItem) {
        let section = self.section;
        self.sections[section].items.push(item);
        self.item = Some((section, self.sections[section].items.len() - 1));
    }

    fn item_mut(&mut self) -> Option<&mut PlanItem> {
        let (s, i) = self.item?;
        self.sections.get_mut(s)?.items.get_mut(i)
    }

    fn push_prose(&mut self, text: String) {
        let section = self.section;
        self.sections[section].prose.push(text);
    }

    fn add_to_item(&mut self, raw: &str) {
        let strip = self.column.min(leading_ws(raw));
        let line: String = raw.chars().skip(strip).collect();
        let label = if self.fenced {
            None
        } else {
            label_re().captures(&plain_line(&line)).map(|c| {
                let name = c.get(1).map_or("", |m| m.as_str()).to_string();
                let rest = c.get(2).map_or("", |m| m.as_str()).to_string();
                (name, rest)
            })
        };
        let (blank, mode, fenced) = (self.blank, self.mode, self.fenced);
        if let Some((name, rest)) = label {
            self.mode = label_kind(&name);
            if !rest.is_empty() {
                let paths = self.mode == Kind::Paths;
                if let Some(item) = self.item_mut() {
                    if paths {
                        item.paths.push(rest)
                    } else {
                        item.tests.push(rest)
                    }
                }
            }
        } else if mode == Kind::Work || fenced {
            if let Some(item) = self.item_mut() {
                if blank {
                    item.lines.push(String::new());
                }
                item.lines.push(line.trim_end().to_string());
            }
        } else {
            let text = plain_line(&line);
            if let Some(item) = self.item_mut() {
                if mode == Kind::Paths {
                    item.paths.push(text)
                } else {
                    item.tests.push(text)
                }
            }
        }
    }

    fn table_row(&mut self, trimmed: &str) {
        let row = cells(trimmed);
        if !divider_re().is_match(trimmed) && row.first().is_some_and(|c| !c.is_empty()) {
            let header = self.table.clone().unwrap_or_default();
            let mut lines = vec![row[0].clone()];
            for (i, cell) in row.iter().enumerate().skip(1) {
                if cell.is_empty() {
                    continue;
                }
                let prefix = header
                    .get(i)
                    .filter(|h| !h.is_empty())
                    .map(|h| format!("{h}: "))
                    .unwrap_or_default();
                lines.push(format!("{prefix}{cell}"));
            }
            self.item = None;
            self.start_detached(PlanItem {
                lines,
                ..PlanItem::default()
            });
        }
        self.blank = false;
    }

    fn start_detached(&mut self, item: PlanItem) {
        let section = self.section;
        self.sections[section].items.push(item);
    }

    fn label(&mut self, trimmed: &str) -> bool {
        let Some(caps) = label_re().captures(trimmed) else {
            return false;
        };
        let name = caps.get(1).map_or("", |m| m.as_str()).to_string();
        let rest = caps.get(2).map_or("", |m| m.as_str()).to_string();
        let parents = self.headings.clone();
        let next = self.open(heading_text(&name), 7, label_kind(&name), &parents);
        if !rest.is_empty() {
            self.sections[next].prose.push(rest);
        }
        true
    }

    fn heading(&mut self, level: usize, body: &str) {
        let sections = &self.sections;
        self.headings.retain(|&h| sections[h].level < level);
        let title = heading_text(body);
        let kind = kind_of(&title)
            .or_else(|| self.headings.last().map(|&h| self.sections[h].kind))
            .unwrap_or(Kind::Work);
        let parents = self.headings.clone();
        let index = self.open(title, level, kind, &parents);
        self.headings.push(index);
    }

    fn list(&mut self, line: &str, marker: &str, rest: &str) {
        let item = PlanItem {
            lines: vec![unbox(rest).trim().to_string()],
            tests: vec![],
            paths: vec![],
            done: checkbox_done_re().is_match(rest),
        };
        self.indent = leading_ws(line);
        self.column = self.indent + marker.chars().count();
        self.mode = Kind::Work;
        self.start_item(item);
    }
}

fn is_fence(trimmed: &str) -> bool {
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

fn read_line(r: &mut Reader, next: Option<&str>, raw: &str) {
    let line = quote_re().replace(raw, "").replace('\t', "    ");
    let trimmed = line.trim().to_string();
    let depth = leading_ws(&line);
    if is_fence(&trimmed) {
        if r.item.is_some() && depth > r.indent {
            r.add_to_item(&line);
        }
        r.fenced = !r.fenced;
        return;
    }
    if r.fenced {
        if r.item.is_some() && (depth > r.indent || trimmed.is_empty()) {
            r.add_to_item(&line);
        }
        return;
    }
    if r.table.is_some() && is_row(&trimmed) {
        r.table_row(&trimmed);
        return;
    }
    r.table = None;
    let next_is_divider = next.is_some_and(|n| divider_re().is_match(n.trim()));
    if r.item.is_none() && is_row(&trimmed) && next_is_divider {
        r.table = Some(cells(&trimmed));
        r.blank = false;
        return;
    }
    if trimmed.is_empty() {
        r.blank = true;
        if r.item.is_none() {
            r.push_prose(String::new());
        }
        return;
    }
    if is_rule(&trimmed) {
        r.item = None;
        return;
    }
    read_block(r, &line, &trimmed, depth);
    r.blank = false;
}

fn read_block(r: &mut Reader, line: &str, trimmed: &str, depth: usize) {
    let nested = r.item.is_some() && depth > r.indent;
    if let Some((level, body)) = heading_match(trimmed).filter(|_| !nested) {
        r.heading(level, &body);
    } else if nested {
        r.add_to_item(line);
    } else if let Some(caps) = list_re().captures(line) {
        let marker = caps.get(2).map_or("", |m| m.as_str()).to_string();
        let rest = caps.get(3).map_or("", |m| m.as_str()).to_string();
        r.list(line, &marker, &rest);
    } else if r.label(trimmed) {
    } else if trimmed.ends_with('?') {
        r.item = None;
        r.questions.push(trimmed.to_string());
    } else if r.item.is_some() && !r.blank {
        r.add_to_item(line);
    } else {
        if r.sections[r.section].level == 7 {
            r.section = r.headings.last().copied().unwrap_or(0);
        }
        r.item = None;
        r.push_prose(trimmed.to_string());
    }
}

/// Reads a plan document. Front matter and HTML comments are dropped; nothing in the text is run.
pub fn read_sections(source: &str) -> ReadPlan {
    let text = source.replace("\r\n", "\n").replace('\r', "\n");
    let text = front_matter_re().replace(&text, "");
    let text = comment_re().replace_all(&text, "");
    let rows: Vec<&str> = text.split('\n').collect();
    let mut reader = Reader::new();
    for (at, raw) in rows.iter().enumerate() {
        read_line(&mut reader, rows.get(at + 1).copied(), raw);
    }
    ReadPlan {
        sections: reader.sections,
        questions: reader.questions,
    }
}

/// Whether a checkbox-free item line is marked done; exposed for planning.
pub fn is_checked(text: &str) -> bool {
    checkbox_done_re().is_match(text)
}
