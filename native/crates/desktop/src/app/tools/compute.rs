//! Background computation for all six developer tools.

use super::*;
use dawsha_devtools::{
    decode_jwt, evaluate_regex, run_cipher, text_diff, CipherRequest, DiffOptions,
};
use std::time::Duration;

const MAX_REGEX_CHARS: usize = 200_000;
const MAX_DIFF_CHARS: usize = 2_000_000;
const MAX_ENCODING_BYTES: usize = 1_000_000;

/// What one computation needs, copied off the window thread's state.
enum Job {
    Jwt(String),
    Json(String, String),
    Encrypt(Box<CipherRequest>),
    Regex {
        pattern: String,
        flags: String,
        text: String,
        replacement: String,
    },
    Diff(String, String, DiffOptions),
    Converter {
        timestamp: String,
        cron: String,
        input: String,
        mode: dawsha_devtools::Encoding,
        decode: bool,
    },
}

/// The page's text without the line break the editor adds at its end.
pub(super) fn typed(content: &iced::widget::text_editor::Content) -> String {
    let mut text = content.text();
    if text.ends_with('\n') && !content.is_empty() {
        text.pop();
    }
    text
}

fn job(tools: &ToolsState, page: ToolPage) -> Job {
    let state = tools.for_page(page);
    let left = state.left.text();
    let right = state.right.text();
    match page {
        ToolPage::Jwt => Job::Jwt(left),
        ToolPage::Json => Job::Json(left, right),
        ToolPage::Encrypt => Job::Encrypt(Box::new(crypto::request(tools))),
        ToolPage::Regex => Job::Regex {
            pattern: typed(&state.left),
            flags: tools.regex_flags.clone(),
            text: right,
            replacement: tools.regex_replacement.clone(),
        },
        ToolPage::Diff => Job::Diff(
            left,
            right,
            DiffOptions {
                ignore_whitespace: state.diff_ignore_whitespace,
                ignore_case: state.diff_ignore_case,
            },
        ),
        // Clean up computes nothing here.
        ToolPage::Converter | ToolPage::Cleanup => Job::Converter {
            timestamp: state.converter_timestamp.clone(),
            cron: state.converter_cron.clone(),
            input: typed(&state.converter_encoding),
            mode: state.converter_mode,
            decode: state.converter_decode,
        },
    }
}

/// How long typing must pause before the page is computed.
fn pause(page: ToolPage) -> Duration {
    Duration::from_millis(match page {
        ToolPage::Json => 300,
        _ => 120,
    })
}

pub(super) fn recompute(app: &mut App) -> Task<Msg> {
    let page = app.tools.page;
    let generation = app.tools.next_generation(page);
    let job = job(&app.tools, page);
    let wait = pause(page);
    let (task, handle) = crate::work::perform(
        async move {
            tokio::time::sleep(wait).await;
            run(job)
        },
        move |(result, ranges, diff_rows)| {
            Msg::Tools(ToolsMsg::Computed(
                page,
                generation,
                Box::new(result),
                ranges,
                diff_rows,
            ))
        },
    )
    .abortable();
    if let Some(slot) = app.tools.pending.get_mut(page.index()) {
        *slot = Some(handle.abort_on_drop());
    }
    task
}

type Answer = (ToolResult, Vec<(usize, usize)>, Vec<dawsha_editor::SideRow>);

fn only(result: ToolResult) -> Answer {
    (result, Vec::new(), Vec::new())
}

fn run(job: Job) -> Answer {
    match job {
        Job::Jwt(token) => only(ToolResult::Jwt(decode_jwt(
            &token,
            chrono::Utc::now().timestamp_millis(),
        ))),
        Job::Json(left, right) => only(ToolResult::Json(format::compare(&left, &right))),
        Job::Encrypt(request) => only(ToolResult::Encrypt(run_cipher(&request))),
        Job::Regex {
            pattern,
            flags,
            text,
            replacement,
        } => regex(&pattern, &flags, &text, &replacement),
        Job::Diff(left, right, options) => diff(&left, &right, options),
        Job::Converter {
            timestamp,
            cron,
            input,
            mode,
            decode,
        } => {
            let now = chrono::Utc::now().timestamp_millis();
            let encoding = if input.is_empty() {
                None
            } else if input.len() > MAX_ENCODING_BYTES {
                Some(Err(
                    "Encoding input is larger than 1 MB, so it was not processed.".into(),
                ))
            } else if decode {
                Some(dawsha_devtools::decode_encoding(mode, &input))
            } else {
                Some(dawsha_devtools::encode_encoding(mode, &input))
            };
            only(ToolResult::Converter(ConverterResult {
                timestamp: (!timestamp.trim().is_empty())
                    .then(|| dawsha_devtools::parse_timestamp(&timestamp, now)),
                cron: (!cron.trim().is_empty())
                    .then(|| dawsha_devtools::describe_cron(&cron, now, 5)),
                encoding,
            }))
        }
    }
}

/// The engine counts in UTF-16 units; the page marks bytes.
fn byte_ranges(text: &str, matches: &[dawsha_devtools::RegexMatch]) -> Vec<(usize, usize)> {
    let mut offsets = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        for _ in 0..c.len_utf16() {
            offsets.push(at);
        }
    }
    offsets.push(text.len());
    matches
        .iter()
        .filter_map(|found| Some((*offsets.get(found.start)?, *offsets.get(found.end)?)))
        .collect()
}

fn regex(pattern: &str, flags: &str, text: &str, replacement: &str) -> Answer {
    if text.encode_utf16().count() > MAX_REGEX_CHARS {
        return only(ToolResult::Regex(Err(
            "Test text is larger than 200,000 characters, so it was not processed.".into(),
        )));
    }
    let result = evaluate_regex(
        pattern,
        flags,
        text,
        (!replacement.is_empty()).then_some(replacement),
    );
    let ranges = result
        .as_ref()
        .map_or_else(|_| Vec::new(), |done| byte_ranges(text, &done.matches));
    (ToolResult::Regex(result), ranges, Vec::new())
}

fn diff(left: &str, right: &str, options: DiffOptions) -> Answer {
    if left.is_empty() && right.is_empty() {
        return only(ToolResult::Diff(Err(
            "Paste text on both sides to compare it.".into(),
        )));
    }
    if left.encode_utf16().count() > MAX_DIFF_CHARS || right.encode_utf16().count() > MAX_DIFF_CHARS
    {
        return only(ToolResult::Diff(Err(
            "Each text is limited to 2,000,000 characters, so this comparison was not processed."
                .into(),
        )));
    }
    let found = text_diff(left, right, options);
    let rows = side_by_side_rows(&found.lines);
    let summary = DiffSummary {
        added: found.added,
        removed: found.removed,
        unchanged: found.unchanged,
        rows: rows.clone(),
    };
    (ToolResult::Diff(Ok(summary)), Vec::new(), rows)
}

fn side_by_side_rows(lines: &[dawsha_devtools::DiffLine]) -> Vec<dawsha_editor::SideRow> {
    use dawsha_devtools::DiffType;
    use dawsha_editor::{LineChange, SideRow};
    let numbered = |number: Option<usize>, text: &str| {
        number.map(|number| (number.saturating_sub(1), text.to_owned()))
    };
    let mut rows = Vec::new();
    let mut rest = lines.iter().peekable();
    while let Some(line) = rest.peek().copied() {
        if line.kind == DiffType::Same {
            rows.push(SideRow {
                left: numbered(line.left_number, &line.line),
                right: numbered(line.right_number, &line.line),
                change: LineChange::Same,
            });
            rest.next();
            continue;
        }
        let mut removed = Vec::new();
        let mut added = Vec::new();
        while let Some(line) = rest.next_if(|line| line.kind != DiffType::Same) {
            if line.kind == DiffType::Delete {
                removed.extend(numbered(line.left_number, &line.line));
            } else {
                added.extend(numbered(line.right_number, &line.line));
            }
        }
        let mut removed = removed.into_iter();
        let mut added = added.into_iter();
        loop {
            let (left, right) = (removed.next(), added.next());
            let change = match (&left, &right) {
                (Some(_), Some(_)) => LineChange::Changed,
                (Some(_), None) => LineChange::Removed,
                (None, Some(_)) => LineChange::Added,
                (None, None) => break,
            };
            rows.push(SideRow {
                left,
                right,
                change,
            });
        }
    }
    rows
}
