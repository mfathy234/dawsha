//! Turns a read plan into task drafts: list items or headed prose, with the criteria and file sections that belong to each.

use regex::Regex;
use std::sync::OnceLock;

use crate::import::{prose_text, section_lines, Kind, ReadPlan};
use crate::limits::{js_len, TEXT_CHARS};
use crate::model::allowed_path;

/// A task before it has an id: the text the workers receive, the words that match files, and the criteria and paths written for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub own: String,
    pub section: usize,
    pub tests: Vec<String>,
    pub paths: Vec<String>,
}

/// Tasks from list items under work sections; questions and context are collected alongside.
pub fn list_drafts(
    plan: &ReadPlan,
    questions: &mut Vec<String>,
    context: &mut Vec<String>,
) -> Vec<Draft> {
    let mut drafts = Vec::new();
    for (index, section) in plan
        .sections
        .as_slice()
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == Kind::Work)
    {
        let intro = prose_text(&section.prose);
        if section.items.is_empty() {
            if !intro.is_empty() {
                context.push(if section.heading.is_empty() {
                    intro
                } else {
                    format!("{}: {intro}", section.heading)
                });
            }
            continue;
        }
        for item in &section.items {
            let own = prose_text(&item.lines);
            if item.done || own.is_empty() {
                continue;
            }
            if item.lines.len() == 1 && own.ends_with('?') {
                questions.push(own);
                continue;
            }
            let full = if intro.is_empty() {
                own.clone()
            } else {
                format!("{own}\n\n{intro}")
            };
            if js_len(&full) > TEXT_CHARS && !intro.is_empty() {
                context.push(intro.clone());
            }
            let text = if js_len(&full) > TEXT_CHARS {
                own.clone()
            } else {
                full
            };
            drafts.push(Draft {
                text,
                own,
                section: index,
                tests: item.tests.clone(),
                paths: item.paths.clone(),
            });
        }
    }
    drafts
}

fn draft(text: String, section: usize) -> Draft {
    Draft {
        own: text.clone(),
        text,
        section,
        tests: vec![],
        paths: vec![],
    }
}

/// Tasks from headed prose when the document has no lists: one task per heading with prose, or one per prose line under untitled text.
pub fn prose_drafts(plan: &ReadPlan, context: &mut Vec<String>) -> Vec<Draft> {
    let sections = plan.sections.as_slice();
    let written: Vec<usize> = (0..sections.len())
        .filter(|&i| sections[i].kind == Kind::Work && !prose_text(&sections[i].prose).is_empty())
        .collect();
    let headed = written
        .iter()
        .filter(|&&i| !sections[i].heading.is_empty())
        .count();
    if headed == 0 {
        return written
            .iter()
            .flat_map(|&i| {
                sections[i]
                    .prose
                    .iter()
                    .filter(|l| !l.is_empty())
                    .map(move |line| draft(line.clone(), i))
            })
            .collect();
    }
    let mut drafts = Vec::new();
    for &index in &written {
        let section = &sections[index];
        let body = prose_text(&section.prose);
        if section.heading.is_empty() || (section.level == 1 && headed > 1) {
            context.push(body);
        } else {
            drafts.push(draft(format!("{}\n\n{body}", section.heading), index));
        }
    }
    drafts
}

/// Criteria or file sections that apply to a draft: those under the same parent heading, or to every draft when none has one.
pub fn shared(plan: &ReadPlan, draft: &Draft, drafts: &[Draft], kind: Kind) -> Vec<String> {
    let sections = plan.sections.as_slice();
    let mut lines = Vec::new();
    for section in sections.iter().filter(|s| s.kind == kind) {
        let parent = section
            .trail
            .iter()
            .rev()
            .find(|&&i| sections[i].kind == Kind::Work)
            .copied();
        let under = |d: &Draft| parent.is_none_or(|p| sections[d.section].trail.contains(&p));
        if under(draft) || !drafts.iter().any(under) {
            lines.extend(section_lines(section));
        }
    }
    lines
}

fn backtick_spans(line: &str) -> Vec<String> {
    static CELL: OnceLock<Regex> = OnceLock::new();
    let re = CELL.get_or_init(|| Regex::new(r"`([^`]+)`").expect("static pattern compiles"));
    re.captures_iter(line)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

fn trim_path(path: &str) -> String {
    let without_dot = path.strip_prefix("./").unwrap_or(path);
    without_dot
        .trim_end_matches([',', ';', ':', '/'])
        .to_string()
}

/// File paths written in the document, unique and safe. A line that names no usable path is reported as a question.
pub fn named_paths(lines: &[String], questions: &mut Vec<String>) -> Vec<String> {
    let mut found_all: Vec<String> = Vec::new();
    for line in lines {
        let quoted = backtick_spans(line);
        let candidates = if quoted.is_empty() {
            vec![line
                .split(char::is_whitespace)
                .next()
                .unwrap_or("")
                .to_string()]
        } else {
            quoted
        };
        let found: Vec<String> = candidates
            .iter()
            .map(|p| trim_path(p))
            .filter(|p| p.contains(['.', '/']) && allowed_path(p))
            .collect();
        if found.is_empty() {
            questions.push(format!("Not a usable file path: {line}"));
        }
        for path in found {
            if !found_all.contains(&path) {
                found_all.push(path);
            }
        }
    }
    found_all
}
