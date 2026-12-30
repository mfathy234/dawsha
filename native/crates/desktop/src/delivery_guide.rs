//! Read-only guide data for a pull request review.

use crate::delivery_detail::DetailView;
use serde::Deserialize;
use std::collections::BTreeMap;

const STEPS_MAX: usize = 12;
const TITLE_MAX: usize = 120;
const SENTENCE_MAX: usize = 500;
const REMARK_MAX: usize = 240;
const FILES_MAX: usize = 32;
const JSON_BYTES_MAX: usize = 64 * 1024;

/// One line range to read in a changed file.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GuideFile {
    pub path: String,
    pub start: u64,
    pub end: u64,
    #[serde(default)]
    pub remark: Option<String>,
}

/// One ordered part of a review.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GuideStep {
    pub title: String,
    pub sentences: Vec<String>,
    pub files: Vec<GuideFile>,
}

/// A guide the person can follow while reading a pull request.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReviewGuide {
    pub steps: Vec<GuideStep>,
}

/// Parses and checks a guide against the current pull request's changed lines.
/// Invalid file ranges are removed; a guide with no usable steps is rejected.
pub fn checked_json(text: &str, view: &DetailView) -> Result<ReviewGuide, String> {
    if text.len() > JSON_BYTES_MAX {
        return Err("The guide was larger than the allowed size.".into());
    }
    let mut guide: ReviewGuide = serde_json::from_str(text)
        .map_err(|_| "The guide was not valid JSON in the expected shape.".to_string())?;
    if guide.steps.len() > STEPS_MAX {
        return Err("The guide had too many steps.".into());
    }
    let ranges = changed_ranges(view);
    guide.steps.retain_mut(|step| {
        if !valid_text(&step.title, TITLE_MAX)
            || !(1..=2).contains(&step.sentences.len())
            || step
                .sentences
                .iter()
                .any(|line| !valid_text(line, SENTENCE_MAX))
            || step.files.len() > FILES_MAX
        {
            return false;
        }
        step.files.retain(|file| {
            valid_text(&file.path, 300)
                && file.start > 0
                && file.end >= file.start
                && file
                    .remark
                    .as_deref()
                    .is_none_or(|remark| valid_text(remark, REMARK_MAX))
                && ranges.get(&file.path).is_some_and(|lines| {
                    lines
                        .iter()
                        .any(|(start, end)| file.start >= *start && file.end <= *end)
                })
        });
        !step.files.is_empty()
    });
    if guide.steps.is_empty() {
        return Err("The guide had no steps that match this pull request.".into());
    }
    Ok(guide)
}

fn valid_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= limit
}

fn changed_ranges(view: &DetailView) -> BTreeMap<String, Vec<(u64, u64)>> {
    let mut ranges = BTreeMap::new();
    for file in &view.files {
        let hunks = file
            .hunks
            .iter()
            .filter_map(|hunk| {
                let lines: Vec<u64> = hunk
                    .lines
                    .iter()
                    .flat_map(|line| [line.old, line.new])
                    .flatten()
                    .collect();
                Some((*lines.iter().min()?, *lines.iter().max()?))
            })
            .collect();
        ranges.insert(file.path.clone(), hunks);
    }
    ranges
}
