//! Reads one agent session file, line by line, into the tokens it used in each local hour.
use crate::agent::Agent;
use crate::charge::{Charge, Work};
use crate::fields::{count, is_type, object, record, text};
use crate::price::{long_after, Tier, Tokens};
use crate::state::{hash64, Reader, Writer};
use crate::time::{hour_key, hour_start, parse_time};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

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
    /// Whether this is the log of a helper (a subagent) rather than of the session itself.
    pub helper: bool,
    /// What was billed, oldest first.
    pub charges: Arc<Vec<Charge>>,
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

/// Claude Code writes a line per streamed message; a message that was written more than once counts once, with its largest figures.
#[derive(Debug, Default)]
pub struct ClaudeUsage {
    /// Each message by the hash of its id: the ids themselves are not kept.
    entries: HashMap<u64, Charge>,
    cwd: Option<String>,
    session_id: Option<String>,
    anonymous: usize,
}

/// The tokens of one Claude usage record; a write with no length said is a 5 minute one.
fn claude_tokens(usage: &Map<String, Value>) -> Tokens {
    let written = count(usage.get("cache_creation_input_tokens"));
    let long = object(usage.get("cache_creation"))
        .map_or(0.0, |split| count(split.get("ephemeral_1h_input_tokens")))
        .min(written);
    Tokens {
        input: count(usage.get("input_tokens")),
        output: count(usage.get("output_tokens")),
        cache_read: count(usage.get("cache_read_input_tokens")),
        write_short: written - long,
        write_long: long,
    }
}

fn claude_work(message: &Map<String, Value>) -> Work {
    message
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|block| is_type(block, "tool_use"))
        .filter_map(|block| block.get("name").and_then(Value::as_str))
        .map(Work::of_tool)
        .max()
        .unwrap_or_default()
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
        let (key, id) = self.message_id(&value, message);
        let tokens = claude_tokens(usage);
        let model = text(message.get("model")).unwrap_or_default();
        let searches = object(usage.get("server_tool_use"))
            .map_or(0.0, |used| count(used.get("web_search_requests")));
        let tier = Tier {
            fast: usage.get("speed").and_then(Value::as_str) == Some("fast"),
            us: usage.get("inference_geo").and_then(Value::as_str) == Some("us"),
            long: false,
        };
        let entry = self.entries.entry(key).or_insert_with(|| Charge {
            id,
            at,
            model: String::new(),
            tier,
            tokens: Tokens::default(),
            searches: 0.0,
            work: Work::default(),
        });
        entry.tokens = entry.tokens.largest(tokens);
        entry.searches = entry.searches.max(searches);
        entry.work = entry.work.max(claude_work(message));
        if entry.model.is_empty() {
            entry.model = model;
        }
        entry.tier.long =
            long_after(&entry.model).is_some_and(|after| entry.tokens.prompt() > after);
    }

    /// The key of a message in this file, and the id another file could repeat it under (0 for none).
    fn message_id(&mut self, value: &Value, message: &Map<String, Value>) -> (u64, u64) {
        match text(message.get("id")).or_else(|| text(value.get("requestId"))) {
            Some(id) => {
                let hash = hash64(id.as_bytes());
                (hash, hash)
            }
            None => {
                self.anonymous += 1;
                let key = format!("line-{}", self.anonymous);
                (hash64(key.as_bytes()), 0)
            }
        }
    }

    fn save(&self, to: &mut Writer) {
        to.maybe_text(self.cwd.as_deref());
        to.maybe_text(self.session_id.as_deref());
        to.u64(self.anonymous as u64);
        to.u64(self.entries.len() as u64);
        for (key, entry) in &self.entries {
            to.u64(*key);
            entry.save(to);
        }
    }

    fn load(from: &mut Reader<'_>) -> Option<Self> {
        let (cwd, session_id) = (from.maybe_text()?, from.maybe_text()?);
        let anonymous = usize::try_from(from.u64()?).ok()?;
        let mut entries = HashMap::new();
        for _ in 0..from.count(84)? {
            let key = from.u64()?;
            entries.insert(key, Charge::load(from)?);
        }
        Some(Self {
            entries,
            cwd,
            session_id,
            anonymous,
        })
    }

    fn usage(&self) -> UsageFile {
        let mut charges: Vec<Charge> = self
            .entries
            .values()
            .filter(|charge| !charge.tokens.is_empty())
            .cloned()
            .collect();
        charges.sort_by_key(|charge| (charge.at, charge.id));
        let mut hours = BTreeMap::new();
        for charge in &charges {
            let tokens = &charge.tokens;
            add_hour(&mut hours, charge.at, tokens.counted(), tokens.cache_read);
        }
        UsageFile {
            agent: Agent::Claude,
            session_id: self.session_id.clone(),
            cwd: self.cwd.clone(),
            hours,
            helper: false,
            charges: Arc::new(charges),
        }
    }
}

/// The running totals Codex reports, as tokens that were new and tokens read from the cache.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct CodexTotals {
    tokens: f64,
    cache_read: f64,
    write: f64,
    output: f64,
}

fn codex_totals(usage: &Map<String, Value>) -> CodexTotals {
    let input = count(usage.get("input_tokens"));
    let cached = count(usage.get("cached_input_tokens"));
    let output = count(usage.get("output_tokens"));
    CodexTotals {
        tokens: (input - cached).max(0.0) + output,
        cache_read: cached,
        write: count(usage.get("cache_write_input_tokens")),
        output,
    }
}

impl CodexTotals {
    /// What was billed between `base` and these totals. Cache reads and writes are parts of the input.
    fn since(&self, base: &CodexTotals) -> Tokens {
        let fresh = (self.tokens - base.tokens).max(0.0);
        let output = (self.output - base.output).max(0.0).min(fresh);
        let write = (self.write - base.write).max(0.0).min(fresh - output);
        Tokens {
            input: fresh - output - write,
            output,
            cache_read: (self.cache_read - base.cache_read).max(0.0),
            write_short: write,
            write_long: 0.0,
        }
    }

    fn less(&self, last: &CodexTotals) -> CodexTotals {
        CodexTotals {
            tokens: (self.tokens - last.tokens).max(0.0),
            cache_read: (self.cache_read - last.cache_read).max(0.0),
            write: (self.write - last.write).max(0.0),
            output: (self.output - last.output).max(0.0),
        }
    }
}

/// Codex writes running totals; each hour gets the growth between two readings, and a total that drops starts again from zero.
#[derive(Debug, Default)]
pub struct CodexUsage {
    hours: BTreeMap<String, HourUsage>,
    /// What was billed, by hour, model and tier.
    charges: BTreeMap<(String, String, Tier, Work), Charge>,
    cwd: Option<String>,
    session_id: Option<String>,
    previous: CodexTotals,
    model: String,
    work: Work,
    /// A helper or a fork: its first totals may hold what its parent already counted.
    forked: bool,
    helper: bool,
}

impl CodexUsage {
    fn save(&self, to: &mut Writer) {
        to.maybe_text(self.cwd.as_deref());
        to.maybe_text(self.session_id.as_deref());
        let previous = &self.previous;
        for value in [
            previous.tokens,
            previous.cache_read,
            previous.write,
            previous.output,
        ] {
            to.f64(value);
        }
        to.text(&self.model);
        to.u32(u32::from(self.forked) | u32::from(self.helper) << 1);
        save_hours(&self.hours, to);
        to.u64(self.charges.len() as u64);
        for charge in self.charges.values() {
            charge.save(to);
        }
    }

    fn load(from: &mut Reader<'_>) -> Option<Self> {
        let (cwd, session_id) = (from.maybe_text()?, from.maybe_text()?);
        let previous = CodexTotals {
            tokens: from.f64()?,
            cache_read: from.f64()?,
            write: from.f64()?,
            output: from.f64()?,
        };
        let model = from.text()?;
        let flags = from.u32()?;
        let hours = load_hours(from)?;
        let mut charges = BTreeMap::new();
        for _ in 0..from.count(76)? {
            let charge = Charge::load(from)?;
            let key = (
                hour_key(charge.at),
                charge.model.clone(),
                charge.tier,
                charge.work,
            );
            charges.insert(key, charge);
        }
        Some(Self {
            hours,
            charges,
            cwd,
            session_id,
            previous,
            model,
            work: Work::default(),
            forked: flags & 1 != 0,
            helper: flags & 2 != 0,
        })
    }

    fn push(&mut self, line: &str) {
        let counted = ["session_meta", "token_count", "turn_context"];
        if !counted.iter().any(|word| line.contains(word)) {
            self.note_work(line);
            return;
        }
        let Some(value) = record(line) else { return };
        let Some(payload) = object(value.get("payload")) else {
            return;
        };
        if is_type(&value, "session_meta") {
            self.meta(payload);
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
        let info = object(payload.get("info"));
        let total = info.and_then(|info| object(info.get("total_token_usage")));
        let (Some(total), Some(at)) = (total, parse_time(value.get("timestamp"))) else {
            return;
        };
        let last = info.and_then(|info| object(info.get("last_token_usage")));
        self.reading(at, codex_totals(total), last);
    }

    /// A helper belongs to the session it was started from.
    fn meta(&mut self, payload: &Map<String, Value>) {
        self.helper |= payload.get("thread_source").and_then(Value::as_str) == Some("subagent");
        self.forked |= self.helper || text(payload.get("forked_from_id")).is_some();
        self.cwd = self.cwd.take().or_else(|| text(payload.get("cwd")));
        let root = text(payload.get("session_id")).filter(|_| self.helper);
        self.session_id = self
            .session_id
            .take()
            .or(root)
            .or_else(|| text(payload.get("id")));
    }

    /// The tools called since the last reading say what the next one paid for.
    fn note_work(&mut self, line: &str) {
        if !line.contains("_call\"") {
            return;
        }
        let work = if line.contains("apply_patch") {
            Work::Building
        } else if line.contains("\"exec") || line.contains("\"shell") {
            Work::Trying
        } else {
            return;
        };
        self.work = self.work.max(work);
    }

    fn reading(&mut self, at: i64, next: CodexTotals, last: Option<&Map<String, Value>>) {
        let reset =
            next.tokens < self.previous.tokens || next.cache_read < self.previous.cache_read;
        let first = self.previous == CodexTotals::default();
        let base = match last {
            Some(last) if first && self.forked => next.less(&codex_totals(last)),
            _ if reset => CodexTotals::default(),
            _ => self.previous,
        };
        self.previous = next;
        let tokens = next.since(&base);
        if tokens.is_empty() {
            return;
        }
        add_hour(&mut self.hours, at, tokens.counted(), tokens.cache_read);
        let prompt = last.map_or(0.0, |last| count(last.get("input_tokens")));
        let tier = Tier {
            long: long_after(&self.model).is_some_and(|after| prompt > after),
            ..Tier::default()
        };
        let work = std::mem::take(&mut self.work);
        let key = (hour_key(at), self.model.clone(), tier, work);
        let model = &self.model;
        self.charges
            .entry(key)
            .or_insert_with(|| Charge {
                id: 0,
                at,
                model: model.clone(),
                tier,
                tokens: Tokens::default(),
                searches: 0.0,
                work,
            })
            .tokens
            .add(&tokens);
    }

    fn usage(&self) -> UsageFile {
        let mut charges: Vec<Charge> = self.charges.values().cloned().collect();
        charges.sort_by_key(|charge| charge.at);
        UsageFile {
            agent: Agent::Codex,
            session_id: self.session_id.clone(),
            cwd: self.cwd.clone(),
            hours: self.hours.clone(),
            helper: self.helper,
            charges: Arc::new(charges),
        }
    }
}

/// Tokens of an agent whose logs name no model, so none of them has a price.
fn unnamed(hours: &BTreeMap<String, HourUsage>) -> Vec<Charge> {
    hours
        .iter()
        .filter_map(|(hour, usage)| {
            Some(Charge {
                id: 0,
                at: hour_start(hour)?,
                model: String::new(),
                tier: Tier::default(),
                tokens: Tokens {
                    input: usage.tokens,
                    cache_read: usage.cache_read,
                    ..Tokens::default()
                },
                searches: 0.0,
                work: Work::default(),
            })
        })
        .collect()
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
            helper: false,
            charges: Arc::new(unnamed(&self.hours)),
        }
    }
}
