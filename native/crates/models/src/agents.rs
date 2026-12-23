//! What each agent offers, read from what its command line prints.

use crate::args::valid_id;
use crate::{Maker, Model};
use serde_json::Value;

const MOST_MODELS: usize = 200;
const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// A name or sentence from another program, on one line and not endless.
pub(crate) fn words(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect::<String>()
        .trim()
        .to_string()
}

fn model(maker: Maker, id: &str, name: &str, efforts: Vec<String>) -> Model {
    Model {
        maker,
        id: id.to_string(),
        name: words(name),
        hint: String::new(),
        efforts,
        local: None,
    }
}

/// Claude Code's own aliases, which always mean the newest model of that name.
pub fn claude() -> Vec<Model> {
    [
        ("Fable", "Hardest work"),
        ("Opus", "Deep reasoning"),
        ("Sonnet", "Everyday coding"),
        ("Haiku", "Quick answers"),
    ]
    .iter()
    .map(|(name, hint)| {
        let efforts = LEVELS.map(str::to_string).to_vec();
        let mut found = model(Maker::Claude, &name.to_ascii_lowercase(), name, efforts);
        found.hint = hint.to_string();
        found
    })
    .collect()
}

/// "GPT-6.3-Astra" as "Astra 6.3"; any other name as it is.
fn codex_name(name: &str) -> String {
    let Some((version, title)) = name
        .strip_prefix("GPT-")
        .and_then(|rest| rest.split_once(['-', ' ']))
    else {
        return name.to_string();
    };
    if version.starts_with(|c: char| c.is_ascii_digit()) && !title.is_empty() {
        format!("{title} {version}")
    } else {
        name.to_string()
    }
}

/// A local model's file name in words: "gemma-4-12b-it" as "Gemma 4 12B".
pub(crate) fn local_name(id: &str) -> String {
    const NOISE: [&str; 4] = ["it", "instruct", "gguf", "latest"];
    let file = id.rsplit('/').next().unwrap_or(id);
    let parts: Vec<String> = file
        .split(['-', '_', ':'])
        .filter(|part| !part.is_empty() && !NOISE.contains(&part.to_ascii_lowercase().as_str()))
        .map(|part| {
            let size = part.strip_suffix(['b', 'B']).is_some_and(|n| {
                !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.')
            });
            let mut letters = part.chars();
            match letters.next() {
                _ if size => part.to_ascii_uppercase(),
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        })
        .collect();
    if parts.is_empty() {
        id.to_string()
    } else {
        parts.join(" ")
    }
}

/// `codex debug models`: the listed models in Codex's own order. `None` when it is not that JSON.
pub(crate) fn codex(text: &str) -> Option<Vec<Model>> {
    let json: Value = serde_json::from_str(text.trim()).ok()?;
    let mut listed: Vec<(i64, Model)> = json
        .get("models")?
        .as_array()?
        .iter()
        .filter(|entry| entry["visibility"] == "list")
        .filter_map(|entry| {
            let id = entry["slug"].as_str().filter(|id| valid_id(id))?;
            let efforts = entry["supported_reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["effort"].as_str())
                .filter(|level| valid_id(level))
                .map(str::to_string)
                .collect();
            let name = entry["display_name"].as_str().unwrap_or(id);
            let mut found = model(Maker::Codex, id, &codex_name(name), efforts);
            found.hint = words(entry["description"].as_str().unwrap_or_default());
            Some((entry["priority"].as_i64().unwrap_or(i64::MAX), found))
        })
        .take(MOST_MODELS)
        .collect();
    listed.sort_by_key(|(priority, _)| *priority);
    Some(listed.into_iter().map(|(_, found)| found).collect())
}

/// The id and name without the level, and the level, when both end in the same one.
fn split_level<'a>(id: &'a str, name: &'a str) -> Option<(&'a str, &'a str, &'static str)> {
    let (base, last) = id.rsplit_once('-')?;
    let level = LEVELS.into_iter().find(|level| *level == last)?;
    let (title, shown) = name.strip_suffix(')')?.rsplit_once(" (")?;
    shown
        .eq_ignore_ascii_case(level)
        .then_some((base, title, level))
}

/// `agy models`: lines of `id<TAB>Name (High)`, one model per name with its levels as efforts.
pub(crate) fn antigravity(text: &str) -> Vec<Model> {
    let mut found: Vec<Model> = Vec::new();
    for line in text.lines().take(MOST_MODELS * LEVELS.len()) {
        let Some((id, name)) = line.split_once('\t') else {
            continue;
        };
        let (id, name) = (id.trim(), name.trim());
        if !valid_id(id) {
            continue;
        }
        let (id, name, level) = match split_level(id, name) {
            Some((base, title, level)) => (base, title, Some(level)),
            None => (id, name, None),
        };
        let same = found
            .iter_mut()
            .find(|m| m.id == id && m.efforts.is_empty() == level.is_none());
        match (same, level) {
            (Some(existing), Some(level)) => existing.efforts.push(level.to_string()),
            (Some(_), None) => {}
            (None, level) => {
                let efforts = level.into_iter().map(str::to_string).collect();
                found.push(model(Maker::Antigravity, id, name, efforts));
            }
        }
    }
    for entry in &mut found {
        entry
            .efforts
            .sort_by_key(|e| LEVELS.iter().position(|level| level == e));
        entry.efforts.dedup();
    }
    found.truncate(MOST_MODELS);
    found
}
