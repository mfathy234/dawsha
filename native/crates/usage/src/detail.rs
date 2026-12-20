//! Reads one Claude Code or Codex session file into the amounts it used per day and model, for the CSV export.
use crate::agent::Agent;
use crate::fields::{count, is_type, object, record, text};
use crate::time::{day_key, parse_time};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

/// What a session used on one day with one model.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageDetail {
    pub day: String,
    pub model: String,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

/// One session: its agent, id, folder and its rows by day and model.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDetail {
    pub agent: Agent,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    pub rows: Vec<UsageDetail>,
}

/// Four token amounts that add up together.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Amounts {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

impl Amounts {
    fn is_empty(self) -> bool {
        self.input + self.output + self.cache_read + self.cache_write <= 0.0
    }

    fn largest(self, other: Amounts) -> Amounts {
        Amounts {
            input: self.input.max(other.input),
            output: self.output.max(other.output),
            cache_read: self.cache_read.max(other.cache_read),
            cache_write: self.cache_write.max(other.cache_write),
        }
    }
}

/// One amount with the time and model it belongs to.
#[derive(Debug, Clone)]
struct Entry {
    at: i64,
    model: String,
    amounts: Amounts,
}

/// Adds every entry into the row of its local day and model; entries with nothing in them are left out.
fn fold_detail(entries: &[Entry]) -> Vec<UsageDetail> {
    let mut rows: BTreeMap<(String, String), UsageDetail> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| !entry.amounts.is_empty()) {
        let day = day_key(entry.at);
        let row = rows
            .entry((day.clone(), entry.model.clone()))
            .or_insert_with(|| UsageDetail {
                day,
                model: entry.model.clone(),
                input: 0.0,
                output: 0.0,
                cache_read: 0.0,
                cache_write: 0.0,
            });
        row.input += entry.amounts.input;
        row.output += entry.amounts.output;
        row.cache_read += entry.amounts.cache_read;
        row.cache_write += entry.amounts.cache_write;
    }
    rows.into_values().collect()
}

/// Reads the detail of one session file. Only Claude Code and Codex are read; Antigravity is not part of the export.
pub enum DetailParser {
    Claude(ClaudeDetail),
    Codex(CodexDetail),
}

impl DetailParser {
    /// A parser for `agent`, or None for an agent whose files the export does not read.
    pub fn for_agent(agent: Agent) -> Option<DetailParser> {
        match agent {
            Agent::Claude => Some(DetailParser::Claude(ClaudeDetail::default())),
            Agent::Codex => Some(DetailParser::Codex(CodexDetail::default())),
            Agent::Agy => None,
        }
    }

    /// Reads one line of the file.
    pub fn push(&mut self, line: &str) {
        match self {
            DetailParser::Claude(parser) => parser.push(line),
            DetailParser::Codex(parser) => parser.push(line),
        }
    }

    /// The detail of everything read so far.
    pub fn finish(self) -> SessionDetail {
        match self {
            DetailParser::Claude(parser) => parser.finish(),
            DetailParser::Codex(parser) => parser.finish(),
        }
    }
}

/// Claude Code detail: a repeated message counts once, with its largest figures.
#[derive(Debug, Default)]
pub struct ClaudeDetail {
    entries: HashMap<String, Entry>,
    cwd: Option<String>,
    session_id: Option<String>,
    anonymous: usize,
}

impl ClaudeDetail {
    fn push(&mut self, line: &str) {
        if !line.contains("\"usage\"") {
            return;
        }
        let Some(value) = record(line) else { return };
        let Some(message) = object(value.get("message")) else {
            return;
        };
        let Some(usage) = object(message.get("usage")) else {
            return;
        };
        if !is_type(&value, "assistant") {
            return;
        }
        self.cwd = self.cwd.take().or_else(|| text(value.get("cwd")));
        self.session_id = self
            .session_id
            .take()
            .or_else(|| text(value.get("sessionId")));
        let Some(at) = parse_time(value.get("timestamp")) else {
            return;
        };
        let id = text(message.get("id"))
            .or_else(|| text(value.get("requestId")))
            .unwrap_or_else(|| {
                self.anonymous += 1;
                format!("line-{}", self.anonymous)
            });
        let amounts = Amounts {
            input: count(usage.get("input_tokens")),
            output: count(usage.get("output_tokens")),
            cache_read: count(usage.get("cache_read_input_tokens")),
            cache_write: count(usage.get("cache_creation_input_tokens")),
        };
        let model_from_line = text(message.get("model")).unwrap_or_default();
        let entry = match self.entries.get(&id) {
            Some(known) => Entry {
                at: known.at,
                model: if known.model.is_empty() {
                    model_from_line
                } else {
                    known.model.clone()
                },
                amounts: known.amounts.largest(amounts),
            },
            None => Entry {
                at,
                model: model_from_line,
                amounts,
            },
        };
        self.entries.insert(id, entry);
    }

    fn finish(self) -> SessionDetail {
        let entries: Vec<Entry> = self.entries.into_values().collect();
        SessionDetail {
            agent: Agent::Claude,
            session_id: self.session_id,
            cwd: self.cwd,
            rows: fold_detail(&entries),
        }
    }
}

/// Codex detail: the growth between two running totals is one entry, with the model of the turn it came in.
#[derive(Debug, Default)]
pub struct CodexDetail {
    entries: Vec<Entry>,
    cwd: Option<String>,
    session_id: Option<String>,
    model: String,
    previous: Amounts,
}

fn codex_amounts(usage: &Map<String, Value>) -> Amounts {
    let cached = count(usage.get("cached_input_tokens"));
    Amounts {
        input: (count(usage.get("input_tokens")) - cached).max(0.0),
        output: count(usage.get("output_tokens")),
        cache_read: cached,
        cache_write: 0.0,
    }
}

impl CodexDetail {
    fn push(&mut self, line: &str) {
        if !line.contains("session_meta")
            && !line.contains("token_count")
            && !line.contains("turn_context")
        {
            return;
        }
        let Some(value) = record(line) else { return };
        let Some(payload) = object(value.get("payload")) else {
            return;
        };
        if is_type(&value, "session_meta") {
            self.cwd = self.cwd.take().or_else(|| text(payload.get("cwd")));
            self.session_id = self.session_id.take().or_else(|| text(payload.get("id")));
            return;
        }
        if is_type(&value, "turn_context") {
            self.model = text(payload.get("model")).unwrap_or_else(|| self.model.clone());
            return;
        }
        if !is_type(&value, "event_msg")
            || payload.get("type").and_then(Value::as_str) != Some("token_count")
        {
            return;
        }
        let total =
            object(payload.get("info")).and_then(|info| object(info.get("total_token_usage")));
        let (Some(total), Some(at)) = (total, parse_time(value.get("timestamp"))) else {
            return;
        };
        self.add_reading(at, codex_amounts(total));
    }

    fn add_reading(&mut self, at: i64, next: Amounts) {
        let reset = next.input < self.previous.input
            || next.output < self.previous.output
            || next.cache_read < self.previous.cache_read;
        let base = if reset {
            Amounts::default()
        } else {
            self.previous
        };
        let delta = Amounts {
            input: next.input - base.input,
            output: next.output - base.output,
            cache_read: next.cache_read - base.cache_read,
            cache_write: 0.0,
        };
        if delta.input + delta.output + delta.cache_read > 0.0 {
            self.entries.push(Entry {
                at,
                model: self.model.clone(),
                amounts: delta,
            });
        }
        self.previous = next;
    }

    fn finish(self) -> SessionDetail {
        SessionDetail {
            agent: Agent::Codex,
            session_id: self.session_id,
            cwd: self.cwd,
            rows: fold_detail(&self.entries),
        }
    }
}
