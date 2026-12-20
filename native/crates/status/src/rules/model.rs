//! Types of the agent rules engine: rules, matchers, the screen regions they read and their detections.

use serde_json::{Map, Value};
use std::fmt;

/// What a matching rule says an agent is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleState {
    Blocked,
    Working,
    Idle,
}

impl RuleState {
    /// The lowercase name used in rule files.
    pub fn as_str(self) -> &'static str {
        match self {
            RuleState::Blocked => "blocked",
            RuleState::Working => "working",
            RuleState::Idle => "idle",
        }
    }

    /// Parses a state name from a rule file.
    pub fn parse(text: &str) -> Option<RuleState> {
        match text {
            "blocked" => Some(RuleState::Blocked),
            "working" => Some(RuleState::Working),
            "idle" => Some(RuleState::Idle),
            _ => None,
        }
    }
}

/// The part of the screen a rule reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Region {
    Title,
    Recent,
    AfterLastRule,
    BottomLines(usize),
}

impl Region {
    /// Parses `title`, `recent`, `afterLastRule` or `bottomLines(n)` with a count from 1 to 999.
    pub fn parse(text: &str) -> Option<Region> {
        match text {
            "title" => Some(Region::Title),
            "recent" => Some(Region::Recent),
            "afterLastRule" => Some(Region::AfterLastRule),
            _ => parse_bottom_lines(text).map(Region::BottomLines),
        }
    }
}

fn parse_bottom_lines(text: &str) -> Option<usize> {
    let digits = text.strip_prefix("bottomLines(")?.strip_suffix(')')?;
    let well_formed = digits.len() <= 3
        && digits.starts_with(|c: char| ('1'..='9').contains(&c))
        && digits.bytes().all(|b| b.is_ascii_digit());
    if !well_formed {
        return None;
    }
    digits.parse::<usize>().ok()
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Region::Title => write!(f, "title"),
            Region::Recent => write!(f, "recent"),
            Region::AfterLastRule => write!(f, "afterLastRule"),
            Region::BottomLines(count) => write!(f, "bottomLines({count})"),
        }
    }
}

/// One test a rule applies to its region. Leaves hold `contains` or `regex`; `all`, `any` and `not` combine them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matcher {
    pub contains: Option<String>,
    pub regex: Option<String>,
    pub flags: Option<String>,
    pub all: Option<Vec<Matcher>>,
    pub any: Option<Vec<Matcher>>,
    pub not: Option<Box<Matcher>>,
}

impl Matcher {
    /// The matcher as the JSON object a rule file holds, with absent parts left out.
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        for (key, text) in [
            ("contains", &self.contains),
            ("regex", &self.regex),
            ("flags", &self.flags),
        ] {
            if let Some(text) = text {
                object.insert(key.to_string(), Value::String(text.clone()));
            }
        }
        for (key, children) in [("all", &self.all), ("any", &self.any)] {
            if let Some(list) = children {
                object.insert(
                    key.to_string(),
                    Value::Array(list.iter().map(Matcher::to_json).collect()),
                );
            }
        }
        if let Some(inner) = &self.not {
            object.insert("not".to_string(), inner.to_json());
        }
        Value::Object(object)
    }
}

/// A declarative rule: the agent, its state when it matches, its priority and the region and matchers it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentRule {
    pub agent: String,
    pub id: String,
    pub state: RuleState,
    pub priority: i64,
    pub region: Region,
    /// A live boundary such as Codex's last prompt. Defaults to a horizontal divider.
    pub anchor: Option<String>,
    pub matchers: Vec<Matcher>,
}

/// The screen a rule set reads: its text and, when known, the terminal title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen<'a> {
    pub text: &'a str,
    pub title: Option<&'a str>,
}

impl<'a> Screen<'a> {
    /// A screen with text only.
    pub fn new(text: &'a str) -> Self {
        Screen { text, title: None }
    }
}

/// Switches for the engine. `enhanced` turns on the full rule tables and `title_spinner` the busy-title rules.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectionOptions {
    pub enhanced: bool,
    pub title_spinner: bool,
    pub overrides: Vec<AgentRule>,
}

impl Default for DetectionOptions {
    fn default() -> Self {
        DetectionOptions {
            enhanced: true,
            title_spinner: true,
            overrides: Vec::new(),
        }
    }
}

/// The lines of the screen a detection read and the index of the first line a matcher found, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub lines: Vec<String>,
    pub highlight: Option<usize>,
}

/// The winning rule for a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub state: RuleState,
    /// The agent and rule id joined with a dot, such as `codex.live_blocker`.
    pub rule_id: String,
    pub region: Region,
    pub why: String,
    pub evidence: Option<Evidence>,
}
