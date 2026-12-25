//! What Dawsha types into the sessions of a run.

use crate::model::{Check, Run, Task};

fn bullets(lines: &[String]) -> String {
    if lines.is_empty() {
        "- none".into()
    } else {
        lines
            .iter()
            .map(|line| format!("- {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The first prompt of the Orchestrator's own session.
pub fn planner(run: &Run, rules: &[String]) -> String {
    let asking = if run.ask {
        "When no rule covers a question, pass it to the person with `answer` and to_person."
    } else {
        "The person asked you to decide alone: answer every question yourself; each answer is listed for them."
    };
    format!(
        "You are the Orchestrator for this project. Do not change any file yourself.\n\
         Goal: {goal}\n\
         Project rules:\n{rules}\n\
         Checks that run after every task: {checks}\n\n\
         Use the tools of the dawsha-orchestrator MCP server.\n\
         1. Read the project, then call plan_set once with every task: a short id, a title, a one-sentence goal, the \
         files and folders it may change, what it reads, the ids it needs first, and its size (small, normal or hard). \
         Tasks that change different files can run at the same time.\n\
         2. Stop and wait. Nothing starts before the person agrees.\n\
         3. Dawsha starts the tasks and tells you about questions and results. Answer questions with `answer`. Accept \
         finished work with task_accept, or send it back with what is missing. Save lasting decisions with rule_add.\n\
         {asking}",
        goal = run.goal,
        rules = bullets(rules),
        checks = if run.checks.is_empty() { "none".into() } else { run.checks.join(", ") },
    )
}

/// The first prompt of a task's session. `again` is what went wrong the last time.
pub fn task(run: &Run, task: &Task, rules: &[String], again: Option<&str>) -> String {
    let answers: Vec<String> = run
        .questions
        .iter()
        .filter(|q| q.task.as_deref() == Some(task.id.as_str()))
        .filter_map(|q| q.answer.as_ref().map(|a| format!("{} {a}", q.text)))
        .collect();
    let mut text = format!(
        "You do one task of a larger piece of work, in your own git worktree.\n\
         The whole goal: {whole}\n\
         Your task: {title}. {goal}\n\
         You may change only these files and folders:\n{may}\n\
         You may read:\n{reads}\n\
         Project rules:\n{rules}\n",
        whole = run.goal,
        title = task.title,
        goal = task.goal,
        may = bullets(&task.may_change),
        reads = if task.reads.is_empty() {
            "- anything in the project".into()
        } else {
            bullets(&task.reads)
        },
        rules = bullets(rules),
    );
    if !answers.is_empty() {
        text.push_str(&format!("Answers you were given:\n{}\n", bullets(&answers)));
    }
    if let Some(again) = again {
        text.push_str(&format!(
            "An earlier try in this worktree did not pass. Fix this:\n{again}\n"
        ));
    }
    text.push_str(
        "Use the tools of the dawsha-orchestrator MCP server. Call `ask` before you change something others share, \
         and when a rule does not cover a choice. If you need a file outside your list, \
         call `ask` with `files`; only the person can agree. Call `report` with your steps as you go, and with finished true and \
         a one-line summary at the end. Do not commit, merge or push; Dawsha does that.",
    );
    text
}

/// What a worker is told when its work goes back.
pub fn back(reason: &str) -> String {
    format!(
        "Your work did not pass yet. Fix this, then call `report` with finished true again:\n{reason}"
    )
}

/// The failed checks in words.
pub fn failures(checks: &[Check]) -> String {
    checks
        .iter()
        .filter(|check| !check.passed)
        .map(|check| {
            let skip = check.output.chars().count().saturating_sub(2_000);
            let tail: String = check.output.chars().skip(skip).collect();
            format!("The check \"{}\" failed:\n{tail}", check.name)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
