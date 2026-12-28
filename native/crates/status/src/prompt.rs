//! Reads the permission prompts and numbered menus an agent shows on its screen, from the text of its last rows.

use regex::{Captures, Regex};
use std::borrow::Cow;
use std::sync::LazyLock;

const MAX_PROMPT_CHARS: usize = 160;
const NAMES_MAX: usize = 160;
const OPTIONS_MAX: usize = 12;

type Pattern = LazyLock<Option<Regex>>;
type Table = [(&'static Pattern, &'static str)];

fn hit(pattern: &Pattern, text: &str) -> bool {
    pattern.as_ref().is_some_and(|re| re.is_match(text))
}

fn grab<'t>(pattern: &Pattern, text: &'t str) -> Option<Captures<'t>> {
    pattern.as_ref()?.captures(text)
}

fn tool_of(table: &Table, line: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(pattern, _)| hit(pattern, line))
        .map(|(_, tool)| *tool)
}

fn take_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

static ANSI: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]").ok()
});
static MENU_ANSI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").ok());
static BOX_EDGES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\s│┃|╭╮╰╯─━]+|[\s│┃|╭╮╰╯─━]+$").ok());
static QUESTION: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)Do you want to").ok());
static ASKS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)Do you want to|Would you like to").ok());
static COMPACT_COMMAND_ASK: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Do you want to run this command\?").ok());
static OPTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[❯›>▸▶●◉]?\s*([1-9])[.)]\s+(.+)$").ok());
static INLINE_CALL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\b(Bash|Read|Edit|Write|Glob|Grep|NotebookEdit|WebFetch|WebSearch)\((.+)\)").ok()
});
static FILE_LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(.+?)\s*\(\+\d+\s+-\d+\)$").ok());
static LABEL_HOTKEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\s*\(\w+\)$").ok());
static ALWAYS_LABEL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)don'?t ask again|allow for this task|do not ask again|this session|from now on|always|for these files|for commands that start").ok()
});
static DENY_LABEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^No\b|tell (?:Claude|Codex)").ok());
static ONCE_LABEL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^Yes\b").ok());
static AGY_RUN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Run this command\?$").ok());
static AGY_WRITE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Allow creation of this file\?$").ok());
static AGY_FETCH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Allow access to this URL\?$").ok());
static AGY_TOOL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Allow calling this tool\?$").ok());
static AGY_CHOICE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[>❯]?\s*(?:Yes|No)\b").ok());
static AGY_HINT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)Navigate|enter\b").ok());
static DASHES: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[╌╍┄┅┈┉]{8,}$").ok());
static SOLID: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[─━╭╮]{8,}$").ok());
static PROCEED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Do you want to proceed\?").ok());
static HEADER_BASH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Bash command$").ok());
static HEADER_EDIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^Edit file$").ok());
static HEADER_CREATE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Create file$").ok());
static HEADER_WRITE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^Write file$").ok());
static HEADER_READ: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^Read file$").ok());
static HEADER_FETCH: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^Fetch$").ok());
static CODEX_RUN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)would you like to run the following command").ok());
static CODEX_EDIT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)would you like to make the following edits").ok());
/// Words only a Codex prompt carries: its question, and its choice to turn a command down.
static CODEX_MARK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)would you like to run the following command|tell Codex").ok()
});
static AGY_ASKS: [(&Pattern, &str); 4] = [
    (&AGY_RUN, "Bash"),
    (&AGY_WRITE, "Write"),
    (&AGY_FETCH, "WebFetch"),
    (&AGY_TOOL, "Requested action"),
];
static HEADER_TOOLS: [(&Pattern, &str); 6] = [
    (&HEADER_BASH, "Bash"),
    (&HEADER_EDIT, "Edit"),
    (&HEADER_CREATE, "Write"),
    (&HEADER_WRITE, "Write"),
    (&HEADER_READ, "Read"),
    (&HEADER_FETCH, "WebFetch"),
];
static CODEX_TOOLS: [(&Pattern, &str); 2] = [(&CODEX_RUN, "Bash"), (&CODEX_EDIT, "Edit")];
static MENU_EDGES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\s│┃|╭╮╰╯]+|[\s│┃|╭╮╰╯]+$").ok());
static MENU_OPTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[❯›>▸▶●◉]?\s*(\d{1,2})[.)]\s+(.+)$").ok());
static RULE_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[\s─━═\-_]*$").ok());
static HINT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:enter|return)\s+to\s+\w+|esc(?:ape)?\s+to\s+\w+|[↑↓]\s*/?\s*[↑↓]|arrow\s+keys",
    )
    .ok()
});
static OTHER_LABEL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:type something|other|something else|type your own|enter your own)\b").ok()
});
static SKIP_LABEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^chat about this$").ok());
static MENU_ASKS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[?؟:]\s*$").ok());
static SELECTED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*[❯›▸▶]").ok());
static LINK_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"https?://").ok());
static QUESTION_TABS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[←→\s☐☒✔✓]+").ok());
static SUBMIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^submit\b").ok());

/// The line above the question of a permission prompt, without box edges, cut to 160 characters.
pub fn permission_prompt_text(tail: &str) -> String {
    let lines: Vec<String> = tail
        .split('\n')
        .map(strip_box)
        .filter(|line| !line.is_empty())
        .collect();
    let Some(question) = lines.iter().rposition(|line| hit(&QUESTION, line)) else {
        return String::new();
    };
    if question < 1 {
        return String::new();
    }
    let command = command_box(tail).map(|shown| match shown {
        CommandBox::Whole(command) => command,
        CommandBox::Cut => CUT_COMMAND.to_owned(),
    });
    let text = command.as_ref().unwrap_or(&lines[question - 1]);
    if text.chars().count() > MAX_PROMPT_CHARS {
        format!("{}…", take_chars(text, MAX_PROMPT_CHARS - 1))
    } else {
        text.clone()
    }
}

/// How a permission choice answers the prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionOptionKind {
    Once,
    Always,
    Deny,
    Other,
}

/// One numbered choice of a permission prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOption {
    pub number: u32,
    pub label: String,
    pub kind: PermissionOptionKind,
}

/// The tool, command or file, and choices of a permission prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionDetail {
    /// Bash, Edit, Write, Read, WebFetch or 'Requested action' when the prompt names no tool.
    pub tool: String,
    /// The command for Bash, the file for edits. Empty when the prompt does not show one.
    pub target: String,
    pub options: Vec<PermissionOption>,
}

/// Reads the tool, the command or file, and the numbered choices from a permission prompt's screen text.
/// Handles Claude Code's "Bash command" and "Edit file" boxes, Codex's run and edit prompts, and Antigravity's worded asks.
pub fn parse_permission_detail(tail: &str) -> PermissionDetail {
    let lines = clean_tail(tail);
    if let Some(shown) = command_box(tail) {
        return PermissionDetail {
            tool: "Bash".to_owned(),
            target: match shown {
                CommandBox::Whole(command) => command,
                CommandBox::Cut => String::new(),
            },
            options: options_of(&lines),
        };
    }
    if let Some(agy) = agy_detail(&lines) {
        return agy;
    }
    let question = lines.iter().rposition(|line| hit(&ASKS, line));
    let options = options_of(&lines);
    if let Some((tool, target)) = question.and_then(|at| header_at(&lines, at)) {
        return PermissionDetail {
            tool,
            target,
            options,
        };
    }
    if let Some(caps) = grab(&INLINE_CALL, tail) {
        return PermissionDetail {
            tool: caps[1].to_owned(),
            target: caps[2].trim().to_owned(),
            options,
        };
    }
    if let Some(at) = question.filter(|&at| at > 0) {
        if hit(&COMPACT_COMMAND_ASK, &lines[at]) {
            return PermissionDetail {
                tool: "Bash".to_owned(),
                target: lines[at - 1].clone(),
                options,
            };
        }
    }
    PermissionDetail {
        tool: "Requested action".to_owned(),
        target: String::new(),
        options,
    }
}

fn strip_box(line: &str) -> String {
    match BOX_EDGES.as_ref() {
        Some(re) => re.replace_all(line, "").into_owned(),
        None => line.to_owned(),
    }
}

fn clean_tail(tail: &str) -> Vec<String> {
    let plain = match ANSI.as_ref() {
        Some(re) => re.replace_all(tail, "").into_owned(),
        None => tail.to_owned(),
    };
    plain
        .split('\n')
        .map(|line| strip_box(line.replace('\r', "").as_str()).trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

fn option_kind(label: &str) -> PermissionOptionKind {
    if hit(&ALWAYS_LABEL, label) {
        PermissionOptionKind::Always
    } else if hit(&DENY_LABEL, label) {
        PermissionOptionKind::Deny
    } else if hit(&ONCE_LABEL, label) {
        PermissionOptionKind::Once
    } else {
        PermissionOptionKind::Other
    }
}

fn option_number(line: &str) -> Option<u32> {
    grab(&OPTION, line).and_then(|caps| caps[1].parse().ok())
}

/// The numbered choices under the question: the last run that starts at "1.", with wrapped lines joined to their option.
fn options_of(lines: &[String]) -> Vec<PermissionOption> {
    let Some(start) = lines
        .iter()
        .rposition(|line| option_number(line) == Some(1))
    else {
        return Vec::new();
    };
    let mut rows: Vec<(u32, String)> = Vec::new();
    for line in &lines[start..] {
        let expected = rows.last().map_or(1, |(number, _)| number + 1);
        match grab(&OPTION, line) {
            Some(caps) if caps[1].parse::<u32>() == Ok(expected) => {
                rows.push((expected, caps[2].to_owned()))
            }
            _ => {
                if let Some((_, label)) = rows.last_mut() {
                    label.push(' ');
                    label.push_str(line);
                }
            }
        }
    }
    rows.into_iter()
        .map(|(number, label)| {
            let text = strip_hotkey(&label);
            PermissionOption {
                number,
                kind: option_kind(&text),
                label: text,
            }
        })
        .collect()
}

fn strip_hotkey(label: &str) -> String {
    match LABEL_HOTKEY.as_ref() {
        Some(re) => re.replace(label, "").trim().to_owned(),
        None => label.trim().to_owned(),
    }
}

/// Antigravity asks in words with unnumbered choices, so the card names the action and leaves the answer to its own menu.
fn agy_detail(lines: &[String]) -> Option<PermissionDetail> {
    let ask = lines
        .iter()
        .rposition(|line| tool_of(&AGY_ASKS, line).is_some())?;
    let tool = tool_of(&AGY_ASKS, &lines[ask]).unwrap_or("Requested action");
    let target = lines[ask + 1..]
        .iter()
        .find(|line| !hit(&AGY_CHOICE, line) && !hit(&AGY_HINT, line))
        .cloned()
        .unwrap_or_default();
    Some(PermissionDetail {
        tool: tool.to_owned(),
        target,
        options: Vec::new(),
    })
}

/// What a card says when the screen does not show the whole command.
pub const CUT_COMMAND: &str = "Open the session to read the whole command";

/// The command of Claude Code's "Bash command" box, which stands between two dashed lines under the agent's own
/// description of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandBox {
    /// Every line of the command, joined with line breaks.
    Whole(String),
    /// The start of the box is off the screen, so the command cannot be shown.
    Cut,
}

/// Reads the command box that is asking now, or `None` when the screen shows no such box. Text inside the command can
/// look like any part of the box, so the first header and the last dashed line count, and the box's rules must start at
/// its own column and fill its width. When that cannot be shown the box is cut.
pub fn command_box(tail: &str) -> Option<CommandBox> {
    let plain = match ANSI.as_ref() {
        Some(re) => re.replace_all(tail, "").into_owned(),
        None => tail.to_owned(),
    };
    let side = |c: char| c.is_whitespace() || c == '│' || c == '┃';
    let (raw, lines): (Vec<&str>, Vec<&str>) = plain
        .lines()
        .map(|line| (line, line.trim_matches(side)))
        .filter(|(_, line)| !line.is_empty())
        .unzip();
    let question = lines.iter().rposition(|line| hit(&PROCEED, line))?;
    let head = &lines[..question];
    let close = head.iter().rposition(|line| hit(&DASHES, line))?;
    // A solid line under it starts another box: the dashed one belongs to earlier output.
    if head[close..].iter().any(|line| hit(&SOLID, line)) {
        return None;
    }
    Some(match boxed(&raw, &lines, close) {
        Some(inside) => CommandBox::Whole(inside.join("\n")),
        None => CommandBox::Cut,
    })
}

/// Where a line starts and how wide it is drawn.
fn span(line: &str) -> (usize, usize) {
    let column = line.chars().take_while(|c| c.is_whitespace()).count();
    (column, line.trim().chars().count())
}

/// The command lines of the box that ends at the dashed line `close`, when its header and both dashed lines are there.
fn boxed<'a, 't>(raw: &[&str], lines: &'a [&'t str], close: usize) -> Option<&'a [&'t str]> {
    let (column, width) = span(raw[close]);
    let solid = |at: usize| {
        let (start, wide) = span(raw[at]);
        hit(&SOLID, raw[at].trim()) && start <= column && wide >= width
    };
    let header = (1..close).find(|&at| {
        hit(&HEADER_BASH, lines[at]) && solid(at - 1) && span(raw[at]).0 <= span(raw[at - 1]).0 + 1
    })?;
    let open = header
        + lines[header..close]
            .iter()
            .position(|line| hit(&DASHES, line))?;
    let own = |at: usize| hit(&DASHES, raw[at].trim()) && span(raw[at]) == (column, width);
    if !own(open) || !own(close) {
        return None;
    }
    lines
        .get(open + 1..close)
        .filter(|inside| !inside.is_empty())
}

/// The command of a permission question, only when the screen proves it shows all of it: Claude Code's whole command
/// box, or a Codex command whose one line stands right over the first choice. Every place that offers Allow shows this.
pub fn whole_command(tail: &str) -> Option<String> {
    match command_box(tail) {
        // Codex draws no such box, so one on its screen is text of its command.
        Some(CommandBox::Whole(command)) => (!hit(&CODEX_MARK, tail)).then_some(command),
        Some(CommandBox::Cut) => None,
        None => codex_one_line(tail),
    }
}

/// Codex's command, only when the screen has one header and one command line: a second of either may be text of the
/// command itself.
fn codex_one_line(tail: &str) -> Option<String> {
    let lines = clean_tail(tail);
    let header = lines.iter().position(|line| hit(&CODEX_RUN, line))?;
    let headers = lines.iter().filter(|line| hit(&CODEX_RUN, line)).count();
    let commands = lines.iter().filter(|line| line.starts_with("$ ")).count();
    if headers != 1 || commands != 1 {
        return None;
    }
    let shown = header
        + 1
        + lines[header + 1..]
            .iter()
            .position(|line| line.starts_with("$ "))?;
    let first = lines
        .iter()
        .rposition(|line| option_number(line) == Some(1))?;
    if first != shown + 1 {
        return None;
    }
    // The raw line: the cleaned one loses a pipe at its end.
    let plain = match ANSI.as_ref() {
        Some(re) => re.replace_all(tail, "").into_owned(),
        None => tail.to_owned(),
    };
    let side = |c: char| c.is_whitespace() || c == '│' || c == '┃';
    let command = plain
        .lines()
        .filter_map(|line| {
            line.trim_matches(side)
                .strip_prefix(lines[shown].as_str())
                .map(|rest| format!("{}{rest}", lines[shown]))
        })
        .next_back()?;
    let command = command.strip_prefix("$ ")?.trim();
    let cut = command.contains('…') || command.ends_with(['\\', '|', '&']);
    (!command.is_empty() && !cut).then(|| command.to_owned())
}

/// Whether the screen asks to let the agent do something, as opposed to a menu the person picks from.
pub fn asks_permission(tail: &str) -> bool {
    let lines = clean_tail(tail);
    let asks = lines.iter().any(|line| {
        hit(&ASKS, line)
            || tool_of(&AGY_ASKS, line).is_some()
            || (line.starts_with("Allow ") && line.ends_with('?'))
    });
    asks || options_of(&lines).iter().any(|option| {
        matches!(
            option.kind,
            PermissionOptionKind::Once | PermissionOptionKind::Always
        ) || option.label.starts_with("Allow")
            || option.label.starts_with("Approve")
    })
}

/// Whether Enter picks the choice that allows once: no other choice carries the selection mark.
pub fn enter_allows_once(tail: &str) -> bool {
    clean_tail(tail)
        .iter()
        .filter(|line| line.starts_with(['❯', '›', '▸', '▶', '>']))
        .filter_map(|line| option_number(line))
        .next_back()
        .is_none_or(|number| number == 1)
}

/// The text on one line, with a mark where each line of it ends, so two commands never read as one.
pub fn one_line(text: &str) -> String {
    text.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ↵ ")
}

/// The tool and target named above the question, or in Codex's header when the prompt has one.
fn header_at(lines: &[String], question: usize) -> Option<(String, String)> {
    let head = &lines[..question];
    if let Some(index) = head
        .iter()
        .rposition(|line| tool_of(&HEADER_TOOLS, line).is_some())
    {
        let tool = tool_of(&HEADER_TOOLS, &head[index]).unwrap_or("Requested action");
        return Some((
            tool.to_owned(),
            head.get(index + 1).cloned().unwrap_or_default(),
        ));
    }
    let codex = lines
        .iter()
        .rposition(|line| tool_of(&CODEX_TOOLS, line).is_some())?;
    let tool = tool_of(&CODEX_TOOLS, &lines[codex]).unwrap_or("Requested action");
    let after = &lines[codex + 1..];
    if tool == "Bash" {
        let command = after
            .iter()
            .find_map(|line| line.strip_prefix("$ "))
            .map(|line| line.trim().to_owned());
        return Some((tool.to_owned(), command.unwrap_or_default()));
    }
    let file = after.iter().find_map(|line| {
        grab(&FILE_LINE, line)
            .map(|caps| caps[1].to_owned())
            .filter(|path| !path.is_empty())
    });
    Some((tool.to_owned(), file.unwrap_or_default()))
}

/// A numbered picker a user answers with a number key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuOption {
    pub number: u32,
    pub label: String,
    pub description: String,
}

/// A question and the choices under it, as shown on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuPrompt {
    pub question: String,
    pub options: Vec<MenuOption>,
    /// The number of the "Other" choice, which takes a typed answer, when the menu has one.
    pub other_number: Option<u32>,
}

#[derive(Clone, Debug)]
struct Row {
    index: usize,
    number: u32,
    label: String,
}

fn menu_lines(tail: &str) -> Vec<String> {
    let plain = match MENU_ANSI.as_ref() {
        Some(re) => re.replace_all(tail, "").into_owned(),
        None => tail.to_owned(),
    };
    plain
        .split('\n')
        .map(|line| match MENU_EDGES.as_ref() {
            Some(re) => re
                .replace_all(line.replace('\r', "").as_str(), "")
                .trim_end()
                .to_owned(),
            None => line.trim_end().to_owned(),
        })
        .filter(|line| !line.trim().is_empty() && !hit(&RULE_LINE, line))
        .collect()
}

/// The last run of rows numbered 1, 2, 3 in the lines; lines between rows (an option's description) are skipped.
fn last_run(lines: &[String]) -> Vec<Row> {
    let rows: Vec<Row> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let caps = grab(&MENU_OPTION, line.trim())?;
            Some(Row {
                index,
                number: caps[1].parse().ok()?,
                label: caps[2].trim().to_owned(),
            })
        })
        .collect();
    let Some(start) = rows.iter().rposition(|row| row.number == 1) else {
        return Vec::new();
    };
    let mut run: Vec<Row> = Vec::new();
    for row in &rows[start..] {
        let expected = run.last().map_or(1, |last| last.number + 1);
        if row.number != expected {
            break;
        }
        run.push(row.clone());
    }
    run
}

fn describe(lines: &[String], row: usize, next: Option<usize>) -> String {
    let end = next.unwrap_or(lines.len());
    let joined = lines[row + 1..end]
        .iter()
        .filter(|line| !hit(&HINT, line))
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join(" ");
    take_chars(&joined, NAMES_MAX * 2)
}

fn question_before(lines: &[String], first: usize) -> String {
    for line in lines[..first].iter().rev() {
        let text = match QUESTION_TABS.as_ref() {
            Some(re) => Cow::Owned(re.replace(line.trim(), "").into_owned()),
            None => Cow::Borrowed(line.trim()),
        };
        if !text.is_empty() && !hit(&HINT, &text) && !hit(&LINK_LINE, &text) {
            return take_chars(&text, NAMES_MAX * 3);
        }
    }
    String::new()
}

/// A live picker: one of its rows carries the selection mark, and it asks something or says which keys answer it.
/// A reply's own numbered list has no such mark, whatever its last line before the numbers asks.
fn is_picker(lines: &[String], run: &[Row], question: &str) -> bool {
    let marked = run.iter().any(|row| hit(&SELECTED, &lines[row.index]));
    let first = run.first().map_or(0, |row| row.index);
    marked && (hit(&MENU_ASKS, question) || lines[first..].iter().any(|line| hit(&HINT, line)))
}

/// Reads a numbered menu from the screen text: its question and the rows a number key chooses.
/// None when there are fewer than two choices, or when the text is a plain numbered list in a reply.
pub fn parse_menu_prompt(tail: &str) -> Option<MenuPrompt> {
    let lines = menu_lines(tail);
    let run = last_run(&lines);
    if run.len() < 2 || run.len() > OPTIONS_MAX {
        return None;
    }
    let options: Vec<MenuOption> = run
        .iter()
        .enumerate()
        .map(|(at, row)| MenuOption {
            number: row.number,
            label: row.label.clone(),
            description: describe(&lines, row.index, run.get(at + 1).map(|next| next.index)),
        })
        .filter(|option| !hit(&SKIP_LABEL, &option.label))
        .collect();
    let other_number = options
        .iter()
        .find(|option| hit(&OTHER_LABEL, &option.label))
        .map(|option| option.number);
    let choices: Vec<MenuOption> = options
        .into_iter()
        .filter(|option| Some(option.number) != other_number)
        .collect();
    if choices.len() < 2 {
        return None;
    }
    let question = question_before(&lines, run[0].index);
    if !is_picker(&lines, &run, &question) {
        return None;
    }
    Some(MenuPrompt {
        question,
        options: choices,
        other_number,
    })
}

/// The row to press to confirm a review screen ("Submit answers"), from the screen text.
pub fn submit_row_number(tail: &str) -> Option<u32> {
    last_run(&menu_lines(tail))
        .into_iter()
        .find(|row| hit(&SUBMIT, &row.label))
        .map(|row| row.number)
}
