//! Words and patterns that colour a terminal line, and what a matching line also does.

use regex::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::LazyLock;

pub const RULES_MAX: usize = 30;
const PATTERN_MAX: usize = 120;
const LINE_MAX: usize = 2000;
/// A compiled pattern may not take more memory than this.
const SIZE_LIMIT: usize = 1 << 20;

pub const SAMPLE_LINES: [&str; 5] = [
    "error: cannot find module \"./config\"",
    "warning: 2 unused variables",
    "FAIL src/auth.test.ts",
    "✓ 14 tests passed",
    "Build finished in 3.2s",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Color {
    #[default]
    Red,
    Amber,
    Green,
    Blue,
    Purple,
}

impl Color {
    pub const ALL: [Self; 5] = [
        Self::Red,
        Self::Amber,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Amber => "amber",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Amber => "Amber",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }

    pub fn tint(self) -> iced::Color {
        match self {
            Self::Red => iced::Color::from_rgb8(0xf8, 0x51, 0x49),
            Self::Amber => iced::Color::from_rgb8(0xe3, 0xa0, 0x08),
            Self::Green => iced::Color::from_rgb8(0x2e, 0xa0, 0x43),
            Self::Blue => iced::Color::from_rgb8(0x38, 0x8b, 0xfd),
            Self::Purple => iced::Color::from_rgb8(0xa3, 0x71, 0xf7),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Notify,
    Needs,
}

impl Trigger {
    fn id(self) -> &'static str {
        match self {
            Self::Notify => "notify",
            Self::Needs => "needs",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub color: Color,
    pub regex: bool,
    pub trigger: Option<Trigger>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlights {
    pub enabled: bool,
    pub rules: Vec<Rule>,
}

impl Default for Highlights {
    fn default() -> Self {
        Self {
            enabled: true,
            rules: default_rules(),
        }
    }
}

pub fn default_rules() -> Vec<Rule> {
    [
        ("error", Color::Red),
        ("failed", Color::Red),
        ("FAIL", Color::Red),
        ("exception", Color::Red),
        ("warning", Color::Amber),
        ("warn", Color::Amber),
        ("passed", Color::Green),
        ("✓", Color::Green),
        ("success", Color::Green),
    ]
    .into_iter()
    .map(|(pattern, color)| Rule {
        pattern: pattern.into(),
        color,
        regex: false,
        trigger: None,
    })
    .collect()
}

fn source(pattern: &str, regex: bool) -> String {
    if regex {
        pattern.to_string()
    } else {
        regex::escape(pattern)
    }
}

fn compile(pattern: &str, regex: bool) -> Option<Regex> {
    RegexBuilder::new(&source(pattern, regex))
        .case_insensitive(true)
        .size_limit(SIZE_LIMIT)
        .build()
        .ok()
}

/// What is wrong with a typed pattern, in words for the person typing it.
pub fn problem(pattern: &str, regex: bool) -> Option<&'static str> {
    let text = pattern.trim();
    if text.is_empty() {
        return Some("Enter a word or pattern.");
    }
    if text.chars().count() > PATTERN_MAX {
        return Some("Use at most 120 characters.");
    }
    match compile(text, regex) {
        None => Some("That is not a valid regular expression."),
        Some(compiled) if compiled.is_match("") => Some("That pattern matches every line."),
        Some(_) => None,
    }
}

/// The key two rules share when they match the same lines.
pub fn same_key(rule: &Rule) -> (bool, String) {
    (rule.regex, rule.pattern.to_lowercase())
}

/// The saved rules; a missing list means the built-in words, a bad or doubled rule is dropped.
pub fn sanitize(value: &Value) -> Highlights {
    if !value.is_object() {
        return Highlights::default();
    }
    let enabled = value.get("enabled").and_then(Value::as_bool) != Some(false);
    let Some(items) = value.get("rules").and_then(Value::as_array) else {
        return Highlights {
            enabled,
            rules: default_rules(),
        };
    };
    let mut seen = BTreeSet::new();
    let rules = items
        .iter()
        .filter_map(|item| {
            let pattern = item.get("pattern")?.as_str()?.trim().to_string();
            let color = item.get("color")?.as_str()?;
            let color = Color::ALL.into_iter().find(|c| c.id() == color)?;
            let regex = item.get("regex").and_then(Value::as_bool) == Some(true);
            let trigger = match item.get("trigger").and_then(Value::as_str) {
                Some("notify") => Some(Trigger::Notify),
                Some("needs") => Some(Trigger::Needs),
                _ => None,
            };
            let rule = Rule {
                pattern,
                color,
                regex,
                trigger,
            };
            (problem(&rule.pattern, regex).is_none() && seen.insert(same_key(&rule)))
                .then_some(rule)
        })
        .take(RULES_MAX)
        .collect();
    Highlights { enabled, rules }
}

pub fn to_value(highlights: &Highlights) -> Value {
    let rules: Vec<Value> = highlights
        .rules
        .iter()
        .map(|rule| {
            let mut value = json!({ "pattern": rule.pattern, "color": rule.color.id() });
            if rule.regex {
                value["regex"] = json!(true);
            }
            if let Some(trigger) = rule.trigger {
                value["trigger"] = json!(trigger.id());
            }
            value
        })
        .collect();
    json!({ "enabled": highlights.enabled, "rules": rules })
}

type Compiled = (Vec<Rule>, Option<RegexSet>);

thread_local! {
    static COMPILED: RefCell<Compiled> = RefCell::new(Default::default());
}

/// All the rules as one pattern set, so a line is read once however many rules there are.
fn compile_all(rules: &[Rule]) -> Option<RegexSet> {
    RegexSetBuilder::new(rules.iter().map(|r| source(&r.pattern, r.regex)))
        .case_insensitive(true)
        .size_limit(SIZE_LIMIT * RULES_MAX)
        .build()
        .ok()
}

static DENIAL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\b(?:no|zero|without(?: any)?)|(?:^|[^\w\s]|\b(?:passed|and|with))\s*\b0)\s+(?:errors?|fail(?:ed|ures?)?|exceptions?|warnings?)\b",
    )
    .ok()
});

/// The line in lower case without words such as "no error" and "0 failed", when it has any.
fn without_denials(line: &str) -> Option<String> {
    let denial = DENIAL.as_ref()?;
    denial
        .is_match(line)
        .then(|| denial.replace_all(line, " ").to_lowercase())
}

/// Whether a matching rule still matches once the denials are gone. A single word is judged so; a regular expression or
/// a phrase means exactly what the person typed.
fn still_there(rule: &Rule, told: Option<&str>) -> bool {
    let exact = rule.regex || rule.pattern.contains(char::is_whitespace);
    told.is_none_or(|told| exact || told.contains(&rule.pattern.to_lowercase()))
}

/// The first rule that matches the line.
pub fn first_match<'a>(rules: &'a [Rule], line: &str) -> Option<&'a Rule> {
    if line.trim().is_empty() {
        return None;
    }
    let line = match line.char_indices().nth(LINE_MAX) {
        Some((end, _)) => &line[..end],
        None => line,
    };
    COMPILED.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != rules {
            *cache = (rules.to_vec(), compile_all(rules));
        }
        let hits = cache.1.as_ref()?.matches(line);
        let told = without_denials(line);
        hits.into_iter()
            .filter_map(|at| rules.get(at))
            .find(|rule| still_there(rule, told.as_deref()))
    })
}
