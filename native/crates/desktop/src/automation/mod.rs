//! Scheduled runs and the prompt queue: the rules without window types, and their saved shape.

pub mod form;
pub mod queue;
pub mod saved;
pub mod schedules;

/// The longest prompt a form accepts, as Electron's prompt box does.
pub const PROMPT_MAX: usize = 8000;

/// A prompt as it is typed into an agent: line breaks and tabs stay, every other control character goes.
pub fn clean_prompt(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// The first `limit` characters of a prompt on one line, ending in "..." when it is longer.
pub fn title_of(prompt: &str, limit: usize) -> String {
    let line = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= limit {
        return line;
    }
    let head: String = line.chars().take(limit.saturating_sub(3)).collect();
    format!("{head}...")
}
