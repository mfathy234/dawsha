//! The session timeline: a reader that follows each session's events as its log grows, and a one-off parse of a whole log for search.

use crate::log_tail::{read_lines, start_offset, LogAgent, LogParser, LogTail};
use crate::parse::{create_line_parser, LineAgent, LineParser};
use crate::timeline::TimelineEvent;
use std::io;
use std::path::{Path, PathBuf};

impl LogParser<Vec<TimelineEvent>> for LineParser {
    fn feed(&mut self, text: &str) {
        LineParser::feed(self, text);
    }

    fn snapshot(&self) -> Vec<TimelineEvent> {
        self.events()
    }
}

/// Claude logs use the Claude format; every other agent's log is read with the Codex format, as the Dawsha 1 parser does.
pub fn line_agent(agent: LogAgent) -> LineAgent {
    match agent {
        LogAgent::Claude => LineAgent::Claude,
        LogAgent::Codex | LogAgent::Agy => LineAgent::Codex,
    }
}

/// A reader of session timelines. `locate` finds a session's log file.
pub fn timeline_tail(
    locate: impl FnMut(&crate::log_tail::LogRequest) -> Option<PathBuf> + 'static,
) -> LogTail<Vec<TimelineEvent>> {
    LogTail::new(
        |agent| -> Box<dyn LogParser<Vec<TimelineEvent>>> {
            Box::new(create_line_parser(line_agent(agent)))
        },
        locate,
    )
}

/// Parses a whole log file (its last LOG_MAX_BYTES when it is bigger), for searching past sessions.
/// Antigravity transcripts are not timelines, so they give no events.
pub fn parse_log_file(agent: LogAgent, path: &Path, size: u64) -> io::Result<Vec<TimelineEvent>> {
    if agent == LogAgent::Agy {
        return Ok(Vec::new());
    }
    let mut parser = create_line_parser(line_agent(agent));
    let (offset, _) = start_offset(path, size)?;
    let read = read_lines(path, offset, size)?;
    parser.feed(&read.text);
    Ok(parser.events())
}
