//! Questions between the workers, the Orchestrator and the person.

use crate::model::{AnsweredBy, Decision, Question, Run, Task, TaskState};

pub const OPTIONS_MAX: usize = 3;
const TEXT_CHARS: usize = 600;
const OPTION_CHARS: usize = 60;
/// The most questions of one task that may be open at once.
const OPEN_MAX: usize = 3;
const QUESTIONS_MAX: usize = 100;
const DECISIONS_MAX: usize = 100;

/// A question as it is asked.
#[derive(Debug, Clone, Default)]
pub struct Asked<'a> {
    pub task: Option<&'a str>,
    pub text: &'a str,
    pub why: &'a str,
    pub options: &'a [String],
    pub for_person: bool,
}

fn line(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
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
    let text = line(asked.text, TEXT_CHARS);
    if text.is_empty() {
        return Err("Write the question.".into());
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
            .map(|option| line(option, OPTION_CHARS))
            .filter(|option| !option.is_empty())
            .take(OPTIONS_MAX)
            .collect(),
        for_person: asked.for_person,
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
    let tasks = if asked.for_person {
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
                state: if task.branch.is_some() {
                    TaskState::Working
                } else {
                    TaskState::Waiting
                },
                ..task.clone()
            },
            _ => task.clone(),
        })
        .collect();
    Ok(Run {
        questions: map_question(run, id, |q| Question {
            answer: Some(answer.clone()),
            allowed,
            answered_by: Some(by),
            answered: Some(now),
            ..q.clone()
        }),
        tasks,
        ..run.clone()
    })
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
