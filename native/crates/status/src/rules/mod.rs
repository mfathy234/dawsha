//! Agent screen rules: which declarative rule wins for a terminal screen, and whether the agent is blocked, busy or idle.

mod model;
mod pattern;
mod tables;
mod validation;

pub use model::{
    AgentRule, Detection, DetectionOptions, Evidence, Matcher, Region, RuleState, Screen,
};
pub use pattern::main_column;
pub use validation::validate_rule_overrides;

use pattern::{evidence_of, last_chars, matches, prepare, region_text, screen_lines};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tables::{builtin_rules, legacy_rule, CODEX_ANCHOR};

/// The agents the engine knows. The shell has no rules and always reads as no detection.
pub const AGENTS: [&str; 3] = ["claude", "codex", "agy"];

const MAX_SCREEN_CHARS: usize = 24_000;
const MEMO_SIZE: usize = 64;
const RULE_BUDGET: Duration = Duration::from_millis(100);

static MEMO: Mutex<Vec<(String, Option<Detection>)>> = Mutex::new(Vec::new());
static SLOW: Mutex<SlowRules> = Mutex::new(SlowRules::new());

/// How many runs in a row over [`RULE_BUDGET`] switch a rule off for the session.
const SLOW_STRIKES: u8 = 3;

/// Rules that ran over their time budget. One slow run on a busy machine is not enough: a rule is
/// switched off for the session only after [`SLOW_STRIKES`] slow runs in a row, and a fast run
/// clears its count.
#[derive(Debug, Default)]
pub struct SlowRules {
    strikes: std::collections::BTreeMap<String, u8>,
    off: BTreeSet<String>,
}

impl SlowRules {
    const fn new() -> Self {
        Self {
            strikes: std::collections::BTreeMap::new(),
            off: BTreeSet::new(),
        }
    }

    /// Records one run of `rule`; true when this run switched it off.
    pub fn record(&mut self, rule: &str, slow: bool) -> bool {
        if !slow {
            self.strikes.remove(rule);
            return false;
        }
        let count = self.strikes.entry(rule.to_string()).or_insert(0);
        *count = count.saturating_add(1);
        if *count >= SLOW_STRIKES {
            self.strikes.remove(rule);
            return self.off.insert(rule.to_string());
        }
        false
    }

    /// Whether `rule` has been switched off for the session.
    pub fn is_off(&self, rule: &str) -> bool {
        self.off.contains(rule)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The winning rule for a screen, or `None` when no rule matches or the agent is not one of [`AGENTS`].
pub fn explain_detection(
    agent: &str,
    screen: Screen<'_>,
    options: &DetectionOptions,
) -> Option<Detection> {
    if !AGENTS.contains(&agent) {
        return None;
    }
    let text = last_chars(screen.text, MAX_SCREEN_CHARS);
    let key = memo_key(agent, screen.title, &text, options);
    {
        let mut memo = lock(&MEMO);
        if let Some(index) = memo.iter().position(|(known, _)| *known == key) {
            let entry = memo.remove(index);
            let hit = entry.1.clone();
            memo.push(entry);
            return hit;
        }
    }
    let result = detect(agent, screen.title.unwrap_or(""), &text, options);
    let mut memo = lock(&MEMO);
    memo.push((key, result.clone()));
    if memo.len() > MEMO_SIZE {
        memo.remove(0);
    }
    result
}

/// The busy, blocked or idle state the winning rule names, or `None` when nothing matches.
pub fn activity_state(
    agent: &str,
    screen: Screen<'_>,
    options: &DetectionOptions,
) -> Option<RuleState> {
    explain_detection(agent, screen, options).map(|detection| detection.state)
}

/// Whether a permission prompt blocks the agent, using the default rules without the enhanced tables.
pub fn detect_permission_prompt(tail: &str, agent: &str) -> bool {
    let options = DetectionOptions {
        enhanced: false,
        ..DetectionOptions::default()
    };
    detect_permission_prompt_with(tail, Some(agent), &options)
}

/// Whether a permission prompt blocks the given agent, or any known agent when `agent` is `None`.
pub fn detect_permission_prompt_with(
    tail: &str,
    agent: Option<&str>,
    options: &DetectionOptions,
) -> bool {
    let candidates: Vec<&str> = agent.map_or_else(|| AGENTS.to_vec(), |only| vec![only]);
    candidates.into_iter().any(|candidate| {
        activity_state(candidate, Screen::new(tail), options) == Some(RuleState::Blocked)
    })
}

fn memo_key(agent: &str, title: Option<&str>, text: &str, options: &DetectionOptions) -> String {
    let overrides = if options.overrides.is_empty() {
        String::new()
    } else {
        format!("{:?}", options.overrides)
    };
    format!(
        "{agent}|{}|{}|{overrides}|{}\u{0}{text}",
        options.enhanced,
        options.title_spinner,
        title.unwrap_or("")
    )
}

fn active_rules(agent: &str, options: &DetectionOptions) -> Vec<AgentRule> {
    let legacy = legacy_rule(agent);
    let legacy = if agent == "codex" && options.enhanced {
        AgentRule {
            region: Region::AfterLastRule,
            anchor: Some(CODEX_ANCHOR.to_string()),
            ..legacy
        }
    } else {
        legacy
    };
    let builtin = builtin_rules()
        .iter()
        .filter(|item| {
            item.agent == agent
                && (options.enhanced
                    || (item.region == Region::Title && item.state == RuleState::Working))
        })
        .cloned();
    let overrides: Vec<AgentRule> = if options.enhanced {
        options
            .overrides
            .iter()
            .filter(|item| item.agent == agent)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let base: Vec<AgentRule> = std::iter::once(legacy)
        .chain(builtin)
        .filter(|item| !overrides.iter().any(|over| over.id == item.id))
        .collect();
    let mut merged: Vec<AgentRule> = base.into_iter().chain(overrides).collect();
    merged.retain(|item| {
        let title_rule = item.region == Region::Title;
        let switched_off = if item.state == RuleState::Working {
            !options.title_spinner
        } else {
            !options.enhanced
        };
        !(title_rule && switched_off)
    });
    merged.sort_by_key(|item| std::cmp::Reverse(item.priority));
    merged
}

fn detect(agent: &str, title: &str, text: &str, options: &DetectionOptions) -> Option<Detection> {
    let lines = screen_lines(text);
    let lines = if agent == "codex" {
        main_column(lines)
    } else {
        lines
    };
    for rule in active_rules(agent, options) {
        let rule_key = format!("{}.{}", rule.agent, rule.id);
        if lock(&SLOW).is_off(&rule_key) {
            continue;
        }
        rule.matchers.iter().for_each(prepare);
        let scope = region_text(&rule, title, &lines);
        let started = Instant::now();
        let matched = rule.matchers.iter().all(|matcher| matches(matcher, &scope));
        // A slow run still counts: its answer is right, only late. Only a person's own rule can be too slow; ours
        // are slow when the PC is busy, and without them a working agent would look idle from then on.
        let own = |over: &AgentRule| over.agent == rule.agent && over.id == rule.id;
        if options.overrides.iter().any(own) {
            lock(&SLOW).record(&rule_key, started.elapsed() > RULE_BUDGET);
        }
        if !matched {
            continue;
        }
        let why = format!(
            "{} matcher(s) matched {}: {}",
            rule.matchers.len(),
            rule.region,
            Value::Array(rule.matchers.iter().map(Matcher::to_json).collect())
        );
        let evidence = evidence_of(&rule, &scope);
        return Some(Detection {
            state: rule.state,
            rule_id: rule_key,
            region: rule.region.clone(),
            why,
            evidence: Some(evidence),
        });
    }
    None
}
