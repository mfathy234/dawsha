//! What the morning report says, read off a run.

use crate::model::{Question, Report, Run};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Morning<'a> {
    pub done: usize,
    pub total: usize,
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// Every file a task changed, once.
    pub files: Vec<&'a str>,
    pub waiting: Option<&'a Question>,
    /// The stretches spent waiting for a usage limit.
    pub limit_waits: Vec<&'a Report>,
}

pub fn morning(run: &Run) -> Morning<'_> {
    let (done, total) = run.progress();
    let files: BTreeSet<&str> = run
        .tasks
        .iter()
        .flat_map(|task| task.changed.iter().map(String::as_str))
        .collect();
    let last = run.worked.iter().filter(|w| !w.waited).map(|w| w.to).max();
    Morning {
        done,
        total,
        from: run.started,
        to: run.ended.or(last),
        files: files.into_iter().collect(),
        waiting: run.asks_person(),
        limit_waits: run.worked.iter().filter(|w| w.waited).collect(),
    }
}
