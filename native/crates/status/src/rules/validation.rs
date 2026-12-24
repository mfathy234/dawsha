//! Checks a user's rule overrides before the engine uses them, and reports the first problem as a plain sentence.

use super::model::{AgentRule, Matcher, Region, RuleState};
use super::pattern::compile;
use super::AGENTS;
use serde_json::{Map, Value};
use std::collections::HashSet;

const MAX_RULES: usize = 100;
const MAX_TEXT: usize = 1000;
const MAX_CHILDREN: usize = 20;
const MAX_DEPTH: usize = 6;
const MAX_ID: usize = 100;
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
const RULE_FIELDS: [&str; 7] = [
    "agent", "id", "state", "priority", "region", "anchor", "matchers",
];
const MATCHER_FIELDS: [&str; 6] = ["contains", "regex", "flags", "all", "any", "not"];

fn fail(path: &str, message: &str) -> String {
    format!("agent-rules.json {path}: {message}")
}

fn text_length_ok(text: &str, max: usize) -> bool {
    !text.is_empty() && text.chars().count() <= max
}

fn check_regex(value: &Value, flags: Option<&Value>, path: &str) -> Result<(), String> {
    let source = value.as_str().filter(|text| text_length_ok(text, MAX_TEXT));
    let source = source.ok_or_else(|| fail(path, "regex must be 1–1000 characters"))?;
    let flags = match flags {
        None => "im",
        Some(raw) => raw
            .as_str()
            .filter(|text| text.chars().all(|c| matches!(c, 'i' | 'm' | 's' | 'u')))
            .ok_or_else(|| fail(path, "regex flags must use i, m, s or u"))?,
    };
    compile(source, flags)
        .map(|_| ())
        .map_err(|reason| fail(path, &format!("invalid regex: {reason}")))
}

fn record(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

fn matcher(value: &Value, path: &str, depth: usize) -> Result<Matcher, String> {
    let object = record(value)
        .filter(|_| depth <= MAX_DEPTH)
        .ok_or_else(|| fail(path, "matcher must be an object nested at most six levels"))?;
    if object.is_empty()
        || object
            .keys()
            .any(|key| !MATCHER_FIELDS.contains(&key.as_str()))
    {
        return Err(fail(path, "unknown or empty matcher"));
    }
    if let Some(contains) = object.get("contains") {
        if !contains
            .as_str()
            .is_some_and(|text| text_length_ok(text, MAX_TEXT))
        {
            return Err(fail(path, "contains must be 1–1000 characters"));
        }
    }
    match (object.get("regex"), object.get("flags")) {
        (Some(source), flags) => check_regex(source, flags, &format!("{path}.regex"))?,
        (None, Some(_)) => return Err(fail(path, "flags require a regex")),
        (None, None) => {}
    }
    for key in ["all", "any"] {
        if let Some(children) = object.get(key) {
            check_children(children, path, key, depth)?;
        }
    }
    if let Some(inner) = object.get("not") {
        matcher(inner, &format!("{path}.not"), depth + 1)?;
    }
    Ok(build_matcher(object))
}

fn build_matcher(object: &Map<String, Value>) -> Matcher {
    let text = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_string);
    let children = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(build_child).collect())
    };
    Matcher {
        contains: text("contains"),
        regex: text("regex"),
        flags: text("flags"),
        all: children("all"),
        any: children("any"),
        not: object.get("not").and_then(build_child).map(Box::new),
    }
}

fn build_child(value: &Value) -> Option<Matcher> {
    value.as_object().map(build_matcher)
}

fn check_children(children: &Value, path: &str, key: &str, depth: usize) -> Result<(), String> {
    let list = children
        .as_array()
        .filter(|list| !list.is_empty() && list.len() <= MAX_CHILDREN);
    let list = list.ok_or_else(|| fail(path, &format!("{key} must have 1–20 matchers")))?;
    for (index, child) in list.iter().enumerate() {
        matcher(child, &format!("{path}.{key}[{index}]"), depth + 1)?;
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn rule(value: &Value, index: usize) -> Result<AgentRule, String> {
    let path = format!("rules[{index}]");
    let object = record(value).ok_or_else(|| fail(&path, "agent must be claude, codex or agy"))?;
    let agent = object
        .get("agent")
        .and_then(Value::as_str)
        .filter(|agent| AGENTS.contains(agent));
    let agent = agent.ok_or_else(|| fail(&path, "agent must be claude, codex or agy"))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id));
    let id = id.ok_or_else(|| {
        fail(
            &path,
            "id must be 1–100 letters, numbers, dots, dashes or underscores",
        )
    })?;
    let state = object
        .get("state")
        .and_then(Value::as_str)
        .and_then(RuleState::parse);
    let state = state.ok_or_else(|| fail(&path, "state must be blocked, working or idle"))?;
    let priority = object
        .get("priority")
        .and_then(Value::as_i64)
        .filter(|value| value.abs() <= MAX_SAFE_INTEGER);
    let priority = priority.ok_or_else(|| fail(&path, "priority must be an integer"))?;
    let region = object
        .get("region")
        .and_then(Value::as_str)
        .and_then(Region::parse);
    let region = region.ok_or_else(|| {
        fail(
            &path,
            "region must be title, recent, afterLastRule or bottomLines(1–999)",
        )
    })?;
    let anchor = match object.get("anchor") {
        Some(anchor) => {
            check_regex(
                anchor,
                Some(&Value::String("m".to_string())),
                &format!("{path}.anchor"),
            )?;
            anchor.as_str().map(str::to_string)
        }
        None => None,
    };
    if object
        .keys()
        .any(|key| !RULE_FIELDS.contains(&key.as_str()))
    {
        return Err(fail(&path, "unknown rule field"));
    }
    let matchers = object
        .get("matchers")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty() && list.len() <= MAX_CHILDREN);
    let matchers = matchers.ok_or_else(|| fail(&path, "matchers must have 1–20 entries"))?;
    let matchers = matchers
        .iter()
        .enumerate()
        .map(|(i, child)| matcher(child, &format!("{path}.matchers[{i}]"), 0))
        .collect::<Result<Vec<Matcher>, String>>()?;
    Ok(AgentRule {
        agent: agent.to_string(),
        id: id.to_string(),
        state,
        priority,
        region,
        anchor,
        matchers,
    })
}

/// Validates a parsed `{ "rules": [...] }` object and returns its rules, or the first problem found.
pub fn validate_rule_overrides(value: &Value) -> Result<Vec<AgentRule>, String> {
    let object =
        record(value).ok_or_else(|| fail("rules", "must be a list of at most 100 rules"))?;
    let list = object
        .get("rules")
        .and_then(Value::as_array)
        .filter(|list| list.len() <= MAX_RULES);
    let list = list.ok_or_else(|| fail("rules", "must be a list of at most 100 rules"))?;
    if object.keys().any(|key| key != "rules") {
        return Err(fail("rules", "unknown top-level field"));
    }
    let rules = list
        .iter()
        .enumerate()
        .map(|(index, item)| rule(item, index))
        .collect::<Result<Vec<AgentRule>, String>>()?;
    let mut seen = HashSet::new();
    if !rules
        .iter()
        .all(|item| seen.insert(format!("{}.{}", item.agent, item.id)))
    {
        return Err(fail("rules", "duplicate agent/id"));
    }
    Ok(rules)
}
