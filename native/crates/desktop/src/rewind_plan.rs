//! What rewinding to a message covers: the files that its reply and every later reply changed, and the words about it.

use dawsha_chat::Turn;

const SHORT_LIMIT: usize = 60;

/// A file a rewind would put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFile {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    /// When the last reply that touched it ended.
    pub touched_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindPlan {
    pub text: String,
    pub at: Option<i64>,
    pub files: Vec<PlanFile>,
}

/// The plan for the message `id`, or None when the thread has no such message of yours.
pub fn rewind_plan<'a>(turns: impl IntoIterator<Item = &'a Turn>, id: &str) -> Option<RewindPlan> {
    let mut turns = turns
        .into_iter()
        .skip_while(|turn| !(turn.role == "user" && turn.id == id))
        .peekable();
    let first = *turns.peek()?;
    let mut files: Vec<PlanFile> = Vec::new();
    let mut touched: Vec<usize> = Vec::new();
    let mut end = None;
    let close = |files: &mut Vec<PlanFile>, touched: &mut Vec<usize>, end: &mut Option<i64>| {
        for index in touched.drain(..) {
            if end.is_some() {
                files[index].touched_at = *end;
            }
        }
        *end = None;
    };
    for (index, turn) in turns.enumerate() {
        if index > 0 && turn.role == "user" {
            close(&mut files, &mut touched, &mut end);
        }
        end = end.max(turn.at);
        let Some(call) = turn.tool.as_ref().filter(|call| call.done && !call.failed) else {
            continue;
        };
        let (Some(path), Some(_)) = (&call.path, call.change) else {
            continue;
        };
        let at = files
            .iter()
            .position(|file| &file.path == path)
            .unwrap_or_else(|| {
                files.push(PlanFile {
                    path: path.clone(),
                    added: 0,
                    removed: 0,
                    touched_at: None,
                });
                files.len() - 1
            });
        files[at].added += call.added;
        files[at].removed += call.removed;
        touched.push(at);
    }
    close(&mut files, &mut touched, &mut end);
    Some(RewindPlan {
        text: first.text.clone(),
        at: first.at,
        files,
    })
}

/// The text on one line, cut with an ellipsis.
pub fn short_text(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SHORT_LIMIT {
        return line;
    }
    let head: String = line.chars().take(SHORT_LIMIT - 1).collect();
    format!("{head}…")
}

/// "10:42" in local time.
pub fn time_label(at: Option<i64>) -> Option<String> {
    let moment = chrono::DateTime::from_timestamp_millis(at?)?;
    Some(
        moment
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string(),
    )
}

pub fn files_word(count: usize) -> String {
    format!("{count} file{}", if count == 1 { "" } else { "s" })
}

/// "a.rs", "a.rs and b.rs" or "a.rs, b.rs and 3 more".
pub fn file_list_text(paths: &[String]) -> String {
    let names: Vec<&str> = paths
        .iter()
        .map(|path| path.rsplit(['\\', '/']).next().unwrap_or(path))
        .collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    }
}

/// The number the next try of `title` gets: "... · try 2" gives 3.
pub fn next_try_number(title: &str) -> usize {
    title
        .rsplit_once(" · try ")
        .and_then(|(_, number)| number.parse::<usize>().ok())
        .map_or(2, |number| number + 1)
}

pub fn tried_title(title: &str) -> String {
    let base = title
        .rsplit_once(" · try ")
        .filter(|(_, number)| number.parse::<usize>().is_ok())
        .map_or(title, |(base, _)| base);
    format!("{base} · try {}", next_try_number(title))
}
