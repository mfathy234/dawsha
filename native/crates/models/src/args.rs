use crate::local::MIN_WINDOW;
use crate::{Maker, Model};

const LONGEST_ID: usize = 200;

/// Whether a word that came from another program can stand as an argument.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= LONGEST_ID
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:/@+".contains(c))
}

/// The level Antigravity is started with when the person picked none it has.
fn level<'a>(model: &'a Model, effort: Option<&str>) -> Option<&'a str> {
    let has = |wanted: &str| model.efforts.iter().find(|e| *e == wanted);
    effort
        .and_then(has)
        .or_else(|| has("medium"))
        .or_else(|| model.efforts.first())
        .map(String::as_str)
}

pub(crate) fn build(model: &Model, effort: Option<&str>, resume: Option<&str>) -> Vec<String> {
    let effort = effort.filter(|e| valid_id(e));
    let resume = resume.filter(|r| valid_id(r));
    let id = Some(model.id.as_str()).filter(|id| valid_id(id));
    let mut args = Vec::new();
    let mut pair = |flag: &str, value: String| args.extend([flag.to_string(), value]);
    match model.maker {
        Maker::Claude => {
            if let Some(id) = id {
                pair("--model", id.into());
            }
            if let Some(effort) = effort {
                pair("--effort", effort.into());
            }
            if let Some(resume) = resume {
                pair("--resume", resume.into());
            }
        }
        Maker::Codex | Maker::Local => {
            if let Some(resume) = resume {
                pair("resume", resume.into());
            }
            if let Some(id) = id {
                pair("-m", id.into());
            }
            if model.maker == Maker::Codex {
                if let Some(effort) = effort {
                    pair("-c", format!("model_reasoning_effort={effort}"));
                }
            } else if let Some(local) = &model.local {
                // `local::prepare` guarantees at least the minimum, whatever the list said before it ran.
                let window = local.loaded.unwrap_or(MIN_WINDOW).max(MIN_WINDOW);
                for setting in [
                    "model_provider=dawsha_local".to_string(),
                    "model_providers.dawsha_local.name=Local".to_string(),
                    format!("model_providers.dawsha_local.base_url={}/v1", local.address),
                    "model_providers.dawsha_local.wire_api=responses".to_string(),
                    format!("model_context_window={window}"),
                ] {
                    pair("-c", setting);
                }
            }
        }
        Maker::Antigravity => {
            if let Some(id) = id {
                let id = match level(model, effort) {
                    Some(level) => format!("{id}-{level}"),
                    None => id.to_string(),
                };
                pair("--model", id);
            }
            if let Some(resume) = resume {
                pair("--conversation", resume.into());
            }
        }
    }
    args
}
