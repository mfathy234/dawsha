//! Reads one agent session file, line by line, into the tokens it used in each local hour.
use crate::agent::Agent;
use crate::fields::{count, is_type, object, record, text};
use crate::state::{hash64, Reader, Writer};
use crate::time::{hour_key, parse_time};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Tokens used in one hour, and how many of them were cache reads (counted apart).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HourUsage {
    pub tokens: f64,
    pub cache_read: f64,
}

/// What one session file says: who it belongs to and its usage by local hour (`YYYY-MM-DDTHH`).
#[derive(Debug, Clone, PartialEq)]
pub struct UsageFile {
    pub agent: Agent,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    pub hours: BTreeMap<String, HourUsage>,
}

/// Adds an amount to the hour of `at`; nothing is added when there is no usage at all.
pub fn add_hour(hours: &mut BTreeMap<String, HourUsage>, at: i64, tokens: f64, cache_read: f64) {
    if tokens <= 0.0 && cache_read <= 0.0 {
        return;
    }
    let entry = hours.entry(hour_key(at)).or_default();
    entry.tokens += tokens;
    entry.cache_read += cache_read;
}

fn save_hours(hours: &BTreeMap<String, HourUsage>, to: &mut Writer) {
    to.u64(hours.len() as u64);
    for (hour, usage) in hours {
        to.text(hour);
        to.f64(usage.tokens);
        to.f64(usage.cache_read);
    }
}

fn load_hours(from: &mut Reader<'_>) -> Option<BTreeMap<String, HourUsage>> {
    let mut hours = BTreeMap::new();
    for _ in 0..from.count(20)? {
        let hour = from.text()?;
        let usage = HourUsage {
            tokens: from.f64()?,
            cache_read: from.f64()?,
        };
        hours.insert(hour, usage);
    }
    Some(hours)
}

/// Reads the lines of one session file in order, then gives the usage it holds.
pub enum UsageParser {
    Claude(ClaudeUsage),
    Codex(CodexUsage),
    Agy(AgyUsage),
}

impl UsageParser {
    /// A parser for the file format of `agent`.
    pub fn for_agent(agent: Agent) -> UsageParser {
        match agent {
            Agent::Claude => UsageParser::Claude(ClaudeUsage::default()),
            Agent::Codex => UsageParser::Codex(CodexUsage::default()),
            Agent::Agy => UsageParser::Agy(AgyUsage::default()),
        }
    }

    /// Reads one line of the file.
    pub fn push(&mut self, line: &str) {
        match self {
            UsageParser::Claude(parser) => parser.push(line),
            UsageParser::Codex(parser) => parser.push(line),
            UsageParser::Agy(parser) => parser.push(line),
        }
    }

    /// The usage of everything read so far.
    pub fn finish(self) -> UsageFile {
        self.usage()
    }

    /// Writes the totals read so far, for [`Self::load`] to go on from after a restart. Only
    /// numbers, hashes and the session's folder and id are written.
    pub fn save(&self, to: &mut Writer) {
        match self {
            UsageParser::Claude(parser) => parser.save(to),
            UsageParser::Codex(parser) => parser.save(to),
            UsageParser::Agy(parser) => parser.save(to),
        }
    }

    /// A parser of `agent` files as [`Self::save`] wrote it; None when anything is out of place.
    pub fn load(agent: Agent, from: &mut Reader<'_>) -> Option<UsageParser> {
        let parser = match agent {
            Agent::Claude => UsageParser::Claude(ClaudeUsage::load(from)?),
            Agent::Codex => UsageParser::Codex(CodexUsage::load(from)?),
            Agent::Agy => UsageParser::Agy(AgyUsage::load(from)?),
        };
        from.done().then_some(parser)
    }

    /// The usage of everything read so far, from a parser that keeps reading.
    pub fn usage(&self) -> UsageFile {
        match self {
            UsageParser::Claude(parser) => parser.usage(),
            UsageParser::Codex(parser) => parser.usage(),
            UsageParser::Agy(parser) => parser.usage(),
        }
    }
}

/// Parses a whole file's text, for a file that is already in memory.
pub fn parse_usage_text(agent: Agent, text: &str) -> UsageFile {
    let mut parser = UsageParser::for_agent(agent);
    for line in text.split('\n') {
        parser.push(line);
    }
    parser.finish()
}

#[derive(Debug, Clone, Copy)]
struct ClaudeEntry {
    at: i64,
    tokens: f64,
    cache_read: f64,
}

/// Claude Code writes a line per streamed message; a message that was written more than once counts once, with its largest figures.
#[derive(Debug, Default)]
pub struct ClaudeUsage {
    /// Each message by the hash of its id: the ids themselves are not kept.
    entries: HashMap<u64, ClaudeEntry>,
    cwd: Option<String>,
    session_id: Option<String>,
    anonymous: usize,
}

impl ClaudeUsage {
    fn push(&mut self, line: &str) {
        if !line.contains("\"usage\"") {
            return;
        }
        let Some(value) = record(line) else { return };
        let Some(message) = object(value.get("message")) else {
            return;
        };
        if !is_type(&value, "assistant") || !message.get("usage").is_some_and(Value::is_object) {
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
        let id = self.message_id(&value, message);
        let usage = object(message.get("usage")).cloned().unwrap_or_default();
        let tokens = count(usage.get("input_tokens"))
            + count(usage.get("output_tokens"))
            + count(usage.get("cache_creation_input_tokens"));
        let cache_read = count(usage.get("cache_read_input_tokens"));
        let entry = match self.entries.get(&id) {
            Some(known) => ClaudeEntry {
                at: known.at,
                tokens: known.tokens.max(tokens),
                cache_read: known.cache_read.max(cache_read),
            },
            None => ClaudeEntry {
                at,
                tokens,
                cache_read,
            },
        };
        self.entries.insert(id, entry);
    }

    fn message_id(&mut self, value: &Value, message: &Map<String, Value>) -> u64 {
        let id = text(message.get("id"))
            .or_else(|| text(value.get("requestId")))
            .unwrap_or_else(|| {
                self.anonymous += 1;
                format!("line-{}", self.anonymous)
            });
        hash64(id.as_bytes())
    }

    fn save(&self, to: &mut Writer) {
        to.maybe_text(self.cwd.as_deref());
        to.maybe_text(self.session_id.as_deref());
        to.u64(self.anonymous as u64);
        to.u64(self.entries.len() as u64);
        for (id, entry) in &self.entries {
            to.u64(*id);
            to.i64(entry.at);
            to.f64(entry.tokens);
            to.f64(entry.cache_read);
        }
    }

    fn load(from: &mut Reader<'_>) -> Option<Self> {
        let (cwd, session_id) = (from.maybe_text()?, from.maybe_text()?);
        let anonymous = usize::try_from(from.u64()?).ok()?;
        let mut entries = HashMap::new();
        for _ in 0..from.count(32)? {
            let id = from.u64()?;
            let entry = ClaudeEntry {
                at: from.i64()?,
                tokens: from.f64()?,
                cache_read: from.f64()?,
            };
            entries.insert(id, entry);
        }
        Some(Self {
            entries,
            cwd,
            session_id,
            anonymous,
        })
    }

    fn usage(&self) -> UsageFile {
        let mut hours = BTreeMap::new();
        for entry in self.entries.values() {
            add_hour(&mut hours, entry.at, entry.tokens, entry.cache_read);
        }
        UsageFile {
            agent: Agent::Claude,
            session_id: self.session_id.clone(),
            cwd: self.cwd.clone(),
            hours,
        }
    }
}

/// The running totals Codex reports, as tokens that were new and tokens read from the cache.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct CodexTotals {
    tokens: f64,
    cache_read: f64,
}

fn codex_totals(usage: &Map<String, Value>) -> CodexTotals {
    let input = count(usage.get("input_tokens"));
    let cached = count(usage.get("cached_input_tokens"));
    CodexTotals {
        tokens: (input - cached).max(0.0) + count(usage.get("output_tokens")),
        cache_read: cached,
    }
}

/// Codex writes running totals; each hour gets the growth between two readings, and a total that drops starts again from zero.
#[derive(Debug, Default)]
pub struct CodexUsage {
    hours: BTreeMap<String, HourUsage>,
    cwd: Option<String>,
    session_id: Option<String>,
    previous: CodexTotals,
}

impl CodexUsage {
    fn save(&self, to: &mut Writer) {
        to.maybe_text(self.cwd.as_deref());
        to.maybe_text(self.session_id.as_deref());
        to.f64(self.previous.tokens);
        to.f64(self.previous.cache_read);
        save_hours(&self.hours, to);
    }

    fn load(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            cwd: from.maybe_text()?,
            session_id: from.maybe_text()?,
            previous: CodexTotals {
                tokens: from.f64()?,
                cache_read: from.f64()?,
            },
            hours: load_hours(from)?,
        })
    }

    fn push(&mut self, line: &str) {
        if !line.contains("session_meta") && !line.contains("token_count") {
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
        let next = codex_totals(total);
        let reset =
            next.tokens < self.previous.tokens || next.cache_read < self.previous.cache_read;
        let base = if reset {
            CodexTotals::default()
        } else {
            self.previous
        };
        add_hour(
            &mut self.hours,
            at,
            next.tokens - base.tokens,
            next.cache_read - base.cache_read,
        );
        self.previous = next;
    }

    fn usage(&self) -> UsageFile {
        UsageFile {
            agent: Agent::Codex,
            session_id: self.session_id.clone(),
            cwd: self.cwd.clone(),
            hours: self.hours.clone(),
        }
    }
}

/// Antigravity writes a planner step with its own input, cache-read and output tokens.
#[derive(Debug, Default)]
pub struct AgyUsage {
    hours: BTreeMap<String, HourUsage>,
}

impl AgyUsage {
    fn save(&self, to: &mut Writer) {
        save_hours(&self.hours, to);
    }

    fn load(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            hours: load_hours(from)?,
        })
    }

    fn push(&mut self, line: &str) {
        if !line.contains("PLANNER_RESPONSE") {
            return;
        }
        let Some(value) = record(line) else { return };
        if !is_type(&value, "PLANNER_RESPONSE") {
            return;
        }
        let Some(at) = parse_time(value.get("created_at")) else {
            return;
        };
        let tokens = count(value.get("input_tokens")) + count(value.get("output_tokens"));
        add_hour(
            &mut self.hours,
            at,
            tokens,
            count(value.get("cache_read_tokens")),
        );
    }

    fn usage(&self) -> UsageFile {
        UsageFile {
            agent: Agent::Agy,
            session_id: None,
            cwd: None,
            hours: self.hours.clone(),
        }
    }
}
