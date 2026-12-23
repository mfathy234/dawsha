//! A session summed up from its chat log: each prompt, the start of the answer, files changed and commands run.

use dawsha_chat::Turn;

const PROMPT_MAX: usize = 220;
const GIST_MAX: usize = 300;
const GIST_SENTENCES: usize = 3;
const COMMAND_MAX: usize = 160;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SummaryTurn {
    pub prompt: String,
    pub gist: String,
    pub files: Vec<String>,
    pub commands: Vec<String>,
}

/// One line of plain text, markup emphasis dropped and runs of whitespace folded.
fn plain(text: &str) -> String {
    text.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clip(text: &str, max: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text.to_string();
    };
    let cut = &text[..end];
    let cut = cut
        .rfind(' ')
        .filter(|&space| space > end / 2)
        .map_or(cut, |space| &cut[..space]);
    format!("{}…", cut.trim_end())
}

/// The first paragraph of a reply, cut to its first few sentences.
fn gist(text: &str) -> String {
    let first = text
        .replace("\r\n", "\n")
        .split("\n\n")
        .map(str::trim)
        .find(|part| !part.is_empty() && !part.starts_with("```"))
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim_start_matches(['#', '>', '-', '*', '+', ' ']))
        .collect::<Vec<_>>()
        .join(" ");
    let line = plain(&first);
    let mut ends = 0;
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?' | '。' | '؟') && chars.peek().is_some_and(|(_, c)| *c == ' ')
        {
            ends += 1;
            if ends == GIST_SENTENCES {
                return clip(&line[..at + c.len_utf8()], GIST_MAX);
            }
        }
    }
    clip(&line, GIST_MAX)
}

/// A turn starts at each message of the user.
pub fn build(turns: &[Turn]) -> Vec<SummaryTurn> {
    let mut out = Vec::new();
    let mut draft = SummaryTurn::default();
    for turn in turns {
        match (turn.role.as_str(), turn.tool.as_deref()) {
            ("user", _) => {
                if draft != SummaryTurn::default() {
                    out.push(std::mem::take(&mut draft));
                }
                draft.prompt = clip(&plain(&turn.text), PROMPT_MAX);
            }
            ("assistant", None) if !turn.text.trim().is_empty() => draft.gist = gist(&turn.text),
            (_, Some(tool)) => {
                if tool.verb == "Ran" {
                    let command = clip(&plain(&tool.target), COMMAND_MAX);
                    if !command.is_empty() {
                        draft.commands.push(command);
                    }
                } else if tool.change.is_some() && !tool.failed {
                    if let Some(path) = tool.path.as_ref().filter(|p| !draft.files.contains(p)) {
                        draft.files.push(path.clone());
                    }
                }
            }
            _ => {}
        }
    }
    if draft != SummaryTurn::default() {
        out.push(draft);
    }
    out
}
