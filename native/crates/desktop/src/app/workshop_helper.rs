//! The card of a helper reads its terminal from its own log: only the one on screen, only the end of the file, and off
//! the window's thread. The text is for the screen alone.

use super::chat_reader::ChatReader;
use super::{App, Layout, Msg};
use crate::workshop::Who;
use dawsha_agents::workers::AgentKind;
use dawsha_chat::{ToolCall, Turn};
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_core::message::HistoryRow;
use dawsha_core::style::{Color, Look, Run, DIM};
use dawsha_sessions::SessionHomes;
use iced::Task;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const EVERY: Duration = Duration::from_millis(900);
/// A log also keeps what was sent to the model, so a few calls can take hundreds of kilobytes.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;
const ROWS: usize = 60;
const ARGUMENT: usize = 72;
const LINE: usize = 400;
const RESULT_LINES: usize = 3;
const RED: Color = Color::Indexed(1);
const GREEN: Color = Color::Indexed(2);

/// The length and time of a log, which say whether it changed.
type Stamp = (u64, Option<SystemTime>);

/// The lines of the helper whose card is shown.
#[derive(Default)]
pub struct HelperLog {
    who: Option<Who>,
    read_at: Option<Instant>,
    reading: bool,
    stamp: Option<Stamp>,
    rows: Vec<HistoryRow>,
}

impl HelperLog {
    /// What was read for this helper; None while there is nothing to show.
    pub fn rows(&self, who: Who) -> Option<&[HistoryRow]> {
        (self.who == Some(who) && !self.rows.is_empty()).then_some(self.rows.as_slice())
    }
}

/// One read, for the helper it was asked for. Nothing found when the file is as before or could not be read.
#[derive(Clone)]
pub struct Answer {
    who: Who,
    found: Option<(Stamp, Vec<HistoryRow>)>,
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Answer")
            .field("who", &self.who)
            .finish_non_exhaustive()
    }
}

/// The helper whose card is on screen: the chosen one, else the one the person walks up to.
fn on_screen(app: &App) -> Option<Who> {
    if app.layout != Layout::Workshop || !app.main_on_screen() {
        return None;
    }
    let near = app.workshop.near.filter(|_| app.workshop.walking);
    let who = app.workshop.picked.or(app.workshop.seat).or(near)?;
    who.helper.map(|_| who)
}

/// Reads the log of the helper on screen about once a second, and forgets it when its card closes.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let who = on_screen(app);
    if app.helper_log.who != who {
        app.helper_log = HelperLog {
            who,
            ..HelperLog::default()
        };
    }
    let log = &app.helper_log;
    let early = log
        .read_at
        .is_some_and(|at| now.saturating_duration_since(at) < EVERY);
    let Some(who) = who.filter(|_| !log.reading && !early) else {
        return Task::none();
    };
    let last = log.stamp;
    let Some(id) = who
        .helper
        .and_then(|key| super::news::helper_id(app, who.session, key))
    else {
        return Task::none();
    };
    let Some(homes) = app.locations.sessions.clone() else {
        return Task::none();
    };
    let folder = session_folder(app, who.session);
    let reader = app.panel.session.reader.clone();
    app.helper_log.reading = true;
    app.helper_log.read_at = Some(now);
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || fetch(&reader, &homes, &id, &folder, last))
                .await
                .ok()
                .flatten()
        },
        move |found| Msg::HelperRead(Answer { who, found }),
    )
}

pub(super) fn read(app: &mut App, answer: Answer) {
    let log = &mut app.helper_log;
    if log.who != Some(answer.who) {
        return;
    }
    log.reading = false;
    let Some((stamp, rows)) = answer.found else {
        return;
    };
    log.stamp = Some(stamp);
    if log.rows != rows {
        log.rows = rows;
        app.redraw.main = true;
    }
}

fn session_folder(app: &App, session: u64) -> String {
    let mut panes = app.panes.iter();
    panes
        .find(|pane| pane.snapshot.session.0 == session)
        .and_then(super::session::request_for)
        .map(|request| request.folder)
        .unwrap_or_default()
}

/// The lines of a log that changed since `last`. `session` is the folder of the helper's lead.
fn fetch(
    reader: &Mutex<ChatReader>,
    homes: &SessionHomes,
    id: &str,
    session: &str,
    last: Option<Stamp>,
) -> Option<(Stamp, Vec<HistoryRow>)> {
    let (agent, path, own) = reader.lock().ok()?.log_of(id)?;
    let path = inside(homes, &path)?;
    let meta = std::fs::metadata(&path).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    if last == Some(stamp) {
        return None;
    }
    let text = tail(&path, meta.len()).ok()?;
    let agent = match agent {
        AgentKind::Claude => "claude",
        AgentKind::Codex => "codex",
    };
    let folders = [own.as_deref().unwrap_or(""), session];
    Some((stamp, lines(agent, &text, &folders)))
}

/// The log as the disk names it, only when it lies in an agent's sessions folder on this PC.
fn inside(homes: &SessionHomes, path: &Path) -> Option<PathBuf> {
    if !is_local(path) || !stays_local(path) {
        return None;
    }
    let path = std::fs::canonicalize(path).ok()?;
    let roots = [homes.claude_projects.clone(), homes.codex.join("sessions")];
    let held = roots.iter().any(|root| {
        is_local(root) && std::fs::canonicalize(root).is_ok_and(|root| path.starts_with(root))
    });
    held.then_some(path)
}

/// The end of the file, from the start of a whole line.
fn tail(path: &Path, length: u64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let from = length.saturating_sub(TAIL_BYTES);
    // One byte early, so a line that starts just here is kept.
    file.seek(SeekFrom::Start(from.saturating_sub(1)))?;
    let mut bytes = Vec::new();
    file.take(TAIL_BYTES + 1).read_to_end(&mut bytes)?;
    let start = match from {
        0 => 0,
        _ => bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(bytes.len(), |at| at + 1),
    };
    Ok(String::from_utf8_lossy(&bytes[start..]).into_owned())
}

/// The newest rows of a log as a terminal prints a session.
fn lines(agent: &str, text: &str, folders: &[&str]) -> Vec<HistoryRow> {
    let mut rows = Vec::new();
    for turn in dawsha_chat::transcript::parse_helper(agent, text) {
        print_turn(&mut rows, &turn, folders);
    }
    let older = rows.len().saturating_sub(ROWS);
    rows.drain(..older);
    rows
}

fn print_turn(rows: &mut Vec<HistoryRow>, turn: &Turn, folders: &[&str]) {
    match (turn.role.as_str(), &turn.tool) {
        ("assistant", _) => said(rows, &turn.text, Color::Default),
        ("notice", _) if turn.notice.is_some() => said(rows, &turn.text, RED),
        ("tool", Some(call)) if call.verb != "Thought" => called(rows, call, folders),
        _ => {}
    }
}

/// What the helper says: a dot, then its words under one another.
fn said(rows: &mut Vec<HistoryRow>, text: &str, dot: Color) {
    let mut lead = "● ";
    for line in text.lines().map(|line| clean(line, LINE)) {
        if line.is_empty() {
            continue;
        }
        rows.push(dotted(format!("{lead}{line}"), dot));
        lead = "  ";
    }
}

fn called(rows: &mut Vec<HistoryRow>, call: &ToolCall, folders: &[&str]) {
    let name = match call.verb.as_str() {
        "Ran" => "Bash",
        "Edited" => "Edit",
        "Created" => "Write",
        "Deleted" => "Delete",
        "Used" => "",
        other => other,
    };
    let argument = match name {
        "Read" | "Edit" | "Write" | "Delete" | "MultiEdit" | "NotebookEdit" => {
            relative(&call.target, folders)
        }
        "Bash" => at_home(&call.target, folders).to_string(),
        _ => call.target.clone(),
    };
    let argument = clean(&argument, ARGUMENT);
    let head = match (name, argument.as_str()) {
        ("", _) => format!("● {argument}"),
        (_, "") => format!("● {name}"),
        ("Grep", _) => format!("● {name}(\"{argument}\")"),
        _ => format!("● {name}({argument})"),
    };
    let dot = if call.failed { RED } else { GREEN };
    rows.push(dotted(head, dot));
    result(rows, &call.output, call.failed);
}

/// The start of what a call printed.
fn result(rows: &mut Vec<HistoryRow>, output: &str, failed: bool) {
    let look = Look {
        fg: if failed { RED } else { Color::Default },
        flags: if failed { 0 } else { DIM },
        ..Look::default()
    };
    let mut printed = output
        .lines()
        .map(|line| clean(line, LINE))
        .skip_while(String::is_empty);
    let mut lead = "  ⎿  ";
    for line in printed.by_ref().take(RESULT_LINES) {
        rows.push(painted(format!("{lead}{line}"), look));
        lead = "     ";
    }
    let more = printed.count();
    if more > 0 {
        let words = if more == 1 { "line" } else { "lines" };
        rows.push(painted(format!("     … +{more} {words}"), look));
    }
}

/// A command without the step into the project's own folder that agents put before it: the card is short.
fn at_home<'a>(command: &'a str, folders: &[&str]) -> &'a str {
    let Some((step, rest)) = command.split_once("&&") else {
        return command;
    };
    let Some(to) = step.trim().strip_prefix("cd ") else {
        return command;
    };
    let plain = |path: &str| {
        let path = path.trim().trim_matches(['"', '\'']).replace('\\', "/");
        let path = path.trim_end_matches('/').to_ascii_lowercase();
        // "/c/work" is how a Unix shell names "c:/work".
        match path.strip_prefix('/').and_then(|path| path.split_once('/')) {
            Some((drive, rest)) if drive.len() == 1 => format!("{drive}:/{rest}"),
            _ => path,
        }
    };
    let to = plain(to);
    let own = !to.is_empty() && folders.iter().any(|folder| plain(folder) == to);
    if own {
        rest.trim_start()
    } else {
        command
    }
}

/// A path under one of the folders, from that folder on.
fn relative(path: &str, folders: &[&str]) -> String {
    let path = path.replace('\\', "/");
    let low = path.to_ascii_lowercase();
    let under = folders.iter().find_map(|folder| {
        let folder = folder.replace('\\', "/").to_ascii_lowercase();
        let folder = folder.trim_end_matches('/');
        if folder.is_empty() {
            return None;
        }
        let rest = low.strip_prefix(folder)?.strip_prefix('/')?;
        Some(path.len() - rest.len())
    });
    match under {
        Some(at) => path[at..].to_string(),
        None => path,
    }
}

/// One line fit for the screen: no colour codes or control characters, and cut at `most`.
fn clean(line: &str, most: usize) -> String {
    let mut kept = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                if chars.next() == Some('[') {
                    chars.by_ref().find(|c| ('@'..='~').contains(c));
                }
            }
            '\t' | '\n' => kept.push_str("  "),
            // Marks that turn the direction of the text could make a line read as another one.
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            c if c.is_control() => {}
            c => kept.push(c),
        }
    }
    let kept = kept.trim_end();
    if kept.chars().count() <= most {
        return kept.to_string();
    }
    let head: String = kept.chars().take(most).collect();
    format!("{head}…")
}

fn run(len: usize, look: Look) -> Run {
    Run {
        len: u16::try_from(len).unwrap_or(u16::MAX),
        look,
    }
}

/// A row whose first character, its dot, has a colour.
fn dotted(text: String, dot: Color) -> HistoryRow {
    let look = Look {
        fg: dot,
        ..Look::default()
    };
    let runs = if text.starts_with('●') && dot != Color::Default {
        vec![run(1, look)]
    } else {
        Vec::new()
    };
    HistoryRow {
        text,
        runs,
        ..HistoryRow::default()
    }
}

fn painted(text: String, look: Look) -> HistoryRow {
    let runs = vec![run(text.chars().count(), look)];
    HistoryRow {
        text,
        runs,
        ..HistoryRow::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = r#"{"isSidechain":true,"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"a","name":"Bash","input":{"command":"git log --oneline --decorate --graph --all --since=yesterday --author=somebody --stat -- src"}}]}}
{"isSidechain":true,"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"one\ntwo\nthree\nfour\nfive"}]}}
{"isSidechain":true,"type":"assistant","message":{"content":[{"type":"tool_use","id":"b","name":"Read","input":{"file_path":"C:\\work\\app\\src\\app.rs"}},{"type":"tool_use","id":"c","name":"Grep","input":{"pattern":"scroll_id","path":"C:\\work\\app"}}]}}
{"isSidechain":true,"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"b","is_error":true,"content":"No such file"}]}}
{"isSidechain":true,"type":"assistant","message":{"content":[{"type":"text","text":"half"#;

    const CODEX: &str = r#"{"type":"event_msg","payload":{"type":"agent_message","message":"Running the tests."}}
{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"cargo test","aggregated_output":"\u001b[31mfailed\u001b[0m","exit_code":1}}}
{"type":"event_msg","payload":{"type":"item_comp"#;

    fn texts(rows: &[HistoryRow]) -> Vec<&str> {
        rows.iter().map(|row| row.text.as_str()).collect()
    }

    #[test]
    fn a_log_reads_like_the_terminal_of_its_agent() {
        let rows = lines("claude", CLAUDE, &["C:/work/app"]);
        let asked = "git log --oneline --decorate --graph --all --since=yesterday --author=somebody --stat -- src";
        let cut: String = asked.chars().take(ARGUMENT).collect();
        let command = format!("● Bash({cut}…)");
        assert_eq!(
            texts(&rows),
            [
                "● Looking.",
                command.as_str(),
                "  ⎿  one",
                "     two",
                "     three",
                "     … +2 lines",
                "● Read(src/app.rs)",
                "  ⎿  No such file",
                "● Grep(\"scroll_id\")",
            ]
        );
        assert_eq!(rows[7].runs[0].look.fg, RED);

        let rows = lines("codex", CODEX, &[]);
        assert_eq!(
            texts(&rows),
            ["● Running the tests.", "● Bash(cargo test)", "  ⎿  failed"]
        );
        assert_eq!(rows[2].runs[0].look.fg, RED);
    }

    #[test]
    fn a_command_shows_without_the_step_into_its_own_folder() {
        let short = |command| at_home(command, &["C:\\work\\app"]);
        assert_eq!(short("cd \"C:/work/app\" && git log"), "git log");
        assert_eq!(short("cd /c/work/app && a && b"), "a && b");
        let other = "cd C:/work/other && git log";
        assert_eq!(short(other), other);
    }

    #[test]
    fn an_answer_for_another_helper_is_ignored() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        let who = |key| Who {
            session: 1,
            helper: Some(key),
        };
        app.helper_log.who = Some(who(7));
        let answer = |key| Answer {
            who: who(key),
            found: Some(((1, None), vec![painted("● hi".into(), Look::default())])),
        };
        read(&mut app, answer(8));
        assert!(app.helper_log.rows(who(7)).is_none() && app.helper_log.rows(who(8)).is_none());
        read(&mut app, answer(7));
        assert_eq!(app.helper_log.rows(who(7)).map(<[_]>::len), Some(1));
    }
}
