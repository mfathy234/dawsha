//! The questions of an AskUserQuestion call the log still waits on: it has the headers and whether several may be chosen,
//! which the screen does not say.

use super::ask::Question;
use dawsha_status::prompt::MenuOption;
use serde_json::Value;

const QUESTIONS_MAX: usize = 4;
const OPTIONS_MAX: usize = 12;
const TEXT_MAX: usize = 600;
const HEADER_MAX: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedAsk {
    pub id: String,
    pub questions: Vec<Question>,
}

fn clip(value: Option<&Value>, max: usize) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(max)
        .collect()
}

fn question_of(raw: &Value) -> Option<Question> {
    let question = clip(raw.get("question"), TEXT_MAX);
    let options: Vec<MenuOption> = raw
        .get("options")?
        .as_array()?
        .iter()
        .take(OPTIONS_MAX)
        .filter_map(|option| {
            let label = clip(option.get("label").or(Some(option)), TEXT_MAX);
            (!label.is_empty()).then(|| (label, clip(option.get("description"), TEXT_MAX)))
        })
        .zip(1..)
        .map(|((label, description), number)| MenuOption {
            number,
            label,
            description,
        })
        .collect();
    if question.is_empty() || options.len() < 2 {
        return None;
    }
    Some(Question {
        header: clip(raw.get("header"), HEADER_MAX),
        question,
        multi: raw.get("multiSelect").and_then(Value::as_bool) == Some(true),
        other_number: u32::try_from(options.len() + 1).ok(),
        options,
    })
}

fn parts(record: &Value) -> &[Value] {
    record
        .pointer("/message/content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The last AskUserQuestion with no result yet. A call with a question that cannot be read gives none, since the picker
/// would fall out of step with the card.
pub fn pending_ask(log: &str) -> Option<LoggedAsk> {
    let mut pending: Option<LoggedAsk> = None;
    for line in log.lines() {
        if !line.contains("AskUserQuestion") && !line.contains("tool_result") {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        for part in parts(&record) {
            let kind = part.get("type").and_then(Value::as_str);
            if kind == Some("tool_use") && part["name"] == "AskUserQuestion" {
                let list = part.pointer("/input/questions").and_then(Value::as_array);
                let shown: Vec<&Value> = list.into_iter().flatten().take(QUESTIONS_MAX).collect();
                let questions: Vec<Question> =
                    shown.iter().filter_map(|raw| question_of(raw)).collect();
                pending =
                    (!questions.is_empty() && questions.len() == shown.len()).then(|| LoggedAsk {
                        id: clip(part.get("id"), TEXT_MAX),
                        questions,
                    });
            } else if kind == Some("tool_result") {
                let answered = part.get("tool_use_id").and_then(Value::as_str);
                if pending.as_ref().map(|ask| ask.id.as_str()) == answered {
                    pending = None;
                }
            }
        }
    }
    pending
}
