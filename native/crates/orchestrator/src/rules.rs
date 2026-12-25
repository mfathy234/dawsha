//! A project's rules: short sentences the person wrote or the Orchestrator learnt from an answer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most rules one project keeps.
pub const RULES_MAX: usize = 40;
/// The most characters of one rule.
pub const RULE_CHARS: usize = 300;
const PROJECTS_MAX: usize = 100;

/// Every project's rules, by project folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(default)]
    pub projects: BTreeMap<String, Vec<String>>,
}

/// One project folder, however it was written.
pub fn key(project: &str) -> String {
    project
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// The rule an answered question becomes. A long question is shortened, never the answer unless it alone is too long.
pub fn learnt(question: &str, answer: &str) -> String {
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = |text: &str, max: usize| -> String {
        if text.chars().count() <= max {
            return text.to_owned();
        }
        let kept: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    };
    let answer = short(&flat(answer), RULE_CHARS);
    let room = RULE_CHARS.saturating_sub(answer.chars().count() + 1);
    if room < 20 {
        return answer;
    }
    format!("{} {answer}", short(&flat(question), room))
}

impl Rules {
    pub fn of(&self, project: &str) -> &[String] {
        self.projects.get(&key(project)).map_or(&[], Vec::as_slice)
    }

    fn with(&self, project: &str, list: Vec<String>) -> Rules {
        let mut projects = self.projects.clone();
        if list.is_empty() {
            projects.remove(&key(project));
        } else {
            projects.insert(key(project), list);
        }
        Rules { projects }
    }

    pub fn added(&self, project: &str, text: &str) -> Result<Rules, String> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || text.chars().count() > RULE_CHARS {
            return Err(format!("A rule is 1 to {RULE_CHARS} characters."));
        }
        let held = self.of(project);
        if held.contains(&text) {
            return Ok(self.clone());
        }
        let full =
            held.len() >= RULES_MAX || (held.is_empty() && self.projects.len() >= PROJECTS_MAX);
        if full {
            return Err("The rules list is full. Remove one first.".into());
        }
        let list = held.iter().cloned().chain([text]).collect();
        Ok(self.with(project, list))
    }

    pub fn removed(&self, project: &str, text: &str) -> Rules {
        let list = self
            .of(project)
            .iter()
            .filter(|rule| *rule != text)
            .cloned()
            .collect();
        self.with(project, list)
    }
}
