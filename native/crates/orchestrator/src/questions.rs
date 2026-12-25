//! Questions between the workers, the Orchestrator and the person.

use crate::model::{AnsweredBy, Decision, Question, Run, Task, TaskState};
use crate::plan::PATHS_MAX;

pub const OPTIONS_MAX: usize = 3;
const TEXT_CHARS: usize = 600;
const OPTION_CHARS: usize = 160;
/// The most questions of one task that may be open at once.
const OPEN_MAX: usize = 3;
const QUESTIONS_MAX: usize = 100;
const DECISIONS_MAX: usize = 100;
/// Ends a question that asks for more files; only [`ask`] writes it, from the files it is given.
const ALSO: &str = "[May it also change:";
/// Starts the question Dawsha itself asks before it runs a check the way a task rewrote it.
pub const REWRITTEN: &str = "Run the checks with the new definitions of";

/// A question as it is asked.
#[derive(Debug, Clone, Default)]
pub struct Asked<'a> {
    pub task: Option<&'a str>,
    pub text: &'a str,
    pub why: &'a str,
    pub options: &'a [String],
    pub for_person: bool,
    /// Files outside its list the task wants to change. Only the person can agree to that.
    pub files: &'a [String],
}

fn line(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

/// One answer to choose from, without the "(Recommended)" some agents add: the first one is marked on screen already.
fn choice(option: &str) -> String {
    const MARK: &str = "(recommended)";
    let whole = line(option, usize::MAX);
    let at = whole.len().saturating_sub(MARK.len());
    let plain = match whole.get(at..) {
        Some(end) if end.eq_ignore_ascii_case(MARK) => whole[..at].trim_end(),
        _ => whole.as_str(),
    };
    line(plain, OPTION_CHARS)
}

fn waiting_on(run: &Run, id: Option<&str>, question: &str) -> Vec<Task> {
    run.tasks
        .iter()
        .map(|task| {
            let asks = Some(task.id.as_str()) == id
                && matches!(task.state, TaskState::Working | TaskState::Waiting);
            if asks {
                Task {
                    state: TaskState::NeedsAnswer {
                        question: question.into(),
                    },
                    ..task.clone()
                }
            } else {
                task.clone()
            }
        })
        .collect()
}

/// Adds a question, or finds the same open one. Gives the run and the question's id.
pub fn ask(run: &Run, asked: &Asked, now: i64) -> Result<(Run, String), String> {
    let mut text = line(&asked.text.replace(ALSO, "("), TEXT_CHARS);
    if text.is_empty() {
        return Err("Write the question.".into());
    }
    let mut for_person = asked.for_person;
    if !asked.files.is_empty() {
        if asked.task.is_none() || asked.files.len() > PATHS_MAX {
            return Err("Ask for files of one task, not too many at once.".into());
        }
        let files = asked
            .files
            .iter()
            .map(|file| {
                crate::paths::clean(file)
                    .filter(|file| !file.contains([',', '[', ']']))
                    .ok_or_else(|| format!("\"{file}\" is not a path a task may change."))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let also = format!("{ALSO} {}]", files.join(", "));
        let room = TEXT_CHARS.saturating_sub(also.chars().count() + 1);
        text = format!("{} {also}", line(&text, room));
        for_person = true;
    }
    if asked.task.is_some_and(|id| run.task(id).is_none()) {
        return Err("There is no such task.".into());
    }
    let open: Vec<&Question> = run
        .questions
        .iter()
        .filter(|q| q.answer.is_none() && q.task.as_deref() == asked.task)
        .collect();
    if let Some(same) = open.iter().find(|q| q.text == text) {
        return Ok((run.clone(), same.id.clone()));
    }
    if open.len() >= OPEN_MAX {
        return Err("Wait for the answers to your open questions first.".into());
    }
    let number = run
        .questions
        .iter()
        .filter_map(|q| q.id.strip_prefix('q')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let id = format!("q{number}");
    let question = Question {
        id: id.clone(),
        task: asked.task.map(str::to_string),
        text,
        why: line(asked.why, TEXT_CHARS),
        options: asked
            .options
            .iter()
            .map(|option| choice(option))
            .filter(|option| !option.is_empty())
            .take(OPTIONS_MAX)
            .collect(),
        for_person,
        asked: now,
        answer: None,
        allowed: None,
        answered_by: None,
        answered: None,
    };
    // The oldest answered ones make room.
    let mut surplus = (run.questions.len() + 1).saturating_sub(QUESTIONS_MAX);
    let questions = run
        .questions
        .iter()
        .filter(|q| {
            let drop = surplus > 0 && q.answer.is_some();
            surplus -= usize::from(drop);
            !drop
        })
        .cloned()
        .chain([question])
        .collect();
    let tasks = if for_person {
        waiting_on(run, asked.task, &id)
    } else {
        run.tasks.clone()
    };
    let next = Run {
        questions,
        tasks,
        ..run.clone()
    };
    Ok((next, id))
}

fn open<'a>(run: &'a Run, id: &str) -> Result<&'a Question, String> {
    run.questions
        .iter()
        .find(|q| q.id == id && q.answer.is_none())
        .ok_or_else(|| "There is no open question with that id.".into())
}

fn map_question(run: &Run, id: &str, change: impl Fn(&Question) -> Question) -> Vec<Question> {
    run.questions
        .iter()
        .map(|q| if q.id == id { change(q) } else { q.clone() })
        .collect()
}

/// The Orchestrator leaves a question to the person.
pub fn to_person(run: &Run, id: &str) -> Result<Run, String> {
    let task = open(run, id)?.task.clone();
    Ok(Run {
        questions: map_question(run, id, |q| Question {
            for_person: true,
            ..q.clone()
        }),
        tasks: waiting_on(run, task.as_deref(), id),
        ..run.clone()
    })
}

/// Answers an open question; a task that waited for it goes on.
pub fn answer(
    run: &Run,
    id: &str,
    answer: &str,
    allowed: Option<bool>,
    by: AnsweredBy,
    now: i64,
) -> Result<Run, String> {
    let held = open(run, id)?;
    if held.for_person && by != AnsweredBy::Person {
        return Err("That question waits for the person.".into());
    }
    let answer = line(answer, TEXT_CHARS);
    if answer.is_empty() {
        return Err("Write the answer.".into());
    }
    let tasks = run
        .tasks
        .iter()
        .map(|task| match &task.state {
            TaskState::NeedsAnswer { question } if question == id => Task {
                state: if task.branch.is_some() && task.session.is_some() {
                    TaskState::Working
                } else {
                    TaskState::Waiting
                },
                ..task.clone()
            },
            _ => task.clone(),
        })
        .collect();
    let next = Run {
        questions: map_question(run, id, |q| Question {
            answer: Some(answer.clone()),
            allowed,
            answered_by: Some(by),
            answered: Some(now),
            ..q.clone()
        }),
        tasks,
        ..run.clone()
    };
    let agreed = by == AnsweredBy::Person && allowed == Some(true);
    match (agreed, &held.task, also(&held.text)) {
        (true, Some(task), files) if !files.is_empty() => Ok(widen(&next, task, &files, now)),
        _ => Ok(next),
    }
}

/// What an answer of "Yes" or "No" grants or refuses; None for any other words.
pub fn yes_no(answer: &str) -> Option<bool> {
    match answer.trim().to_ascii_lowercase().as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// Whether a yes to this question hands out more than words: more files to a task, or a run of rewritten checks.
pub fn grants(question: &Question) -> bool {
    question.text.starts_with(REWRITTEN) || !also(&question.text).is_empty()
}

/// The files a question asks for.
fn also(text: &str) -> Vec<String> {
    text.rsplit_once(ALSO)
        .and_then(|(_, rest)| rest.strip_suffix(']'))
        .map(|list| list.split(", ").filter_map(crate::paths::clean).collect())
        .unwrap_or_default()
}

/// The person agreed to more files for a task.
fn widen(run: &Run, id: &str, files: &[String], now: i64) -> Run {
    let tasks = run
        .tasks
        .iter()
        .map(|task| {
            if task.id != id {
                return task.clone();
            }
            let new = crate::paths::outside(&task.may_change, files);
            Task {
                may_change: task.may_change.iter().cloned().chain(new).collect(),
                ..task.clone()
            }
        })
        .collect();
    let next = Run {
        tasks,
        ..run.clone()
    };
    let line = format!("You let {id} also change {}.", files.join(", "));
    decided(&next, Some(id), &line, now)
}

/// Notes something the Orchestrator decided alone, for the morning report.
pub fn decided(run: &Run, task: Option<&str>, text: &str, now: i64) -> Run {
    let added = Decision {
        task: task.map(str::to_string),
        text: line(text, TEXT_CHARS),
        at: now,
    };
    let skip = run.decisions.len().saturating_sub(DECISIONS_MAX - 1);
    Run {
        decisions: run
            .decisions
            .iter()
            .skip(skip)
            .cloned()
            .chain([added])
            .collect(),
        ..run.clone()
    }
}
