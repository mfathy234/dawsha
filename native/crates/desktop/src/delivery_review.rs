//! The review of one pull request as the person works on it: the diff's lines, the drafts (overall, on a line, or a reply
//! to a thread) and what submitting them sends. Pure, so it is tested without a window or a provider.

use dawsha_devops::model::{LineAnchor, LineComment, ProviderKind, ReviewVote, Side};
use dawsha_devops::runtime::DevopsAction;
use dawsha_editor::{language_for_path, Span, SyntaxHighlighter};
use iced::widget::text_editor;

/// The id a thread's card has on the page, to bring it into view.
pub fn thread_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("review-thread-{id}"))
}

/// The id of the review page's main column.
pub const SCROLL_ID: &str = "review-main";
/// The longest diff of one file that is drawn.
pub const DIFF_LINES_MAX: usize = 1500;
/// Why GitHub cannot take a request for changes with nothing to change.
pub const REQUEST_CHANGES_TEXT: &str =
    "Add an overall comment or a line draft before requesting changes.";

/// What one line of a diff is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Same,
    Added,
    Removed,
}

/// One line of a diff with its number on each side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u64>,
    pub new: Option<u64>,
    pub text: String,
    /// Syntax colours for a dark and for a light theme, filled when the pull request is read.
    pub dark: Vec<Span>,
    pub light: Vec<Span>,
}

impl DiffLine {
    /// Where a comment on this line would go; only changed lines take one.
    pub fn anchor(&self, path: &str) -> Option<LineAnchor> {
        let (side, line) = match self.kind {
            LineKind::Added => (Side::Right, self.new?),
            LineKind::Removed => (Side::Left, self.old?),
            LineKind::Same => return None,
        };
        Some(LineAnchor {
            path: path.to_string(),
            line,
            side,
        })
    }

    /// Whether a thread or draft anchored at `anchor` belongs under this line.
    pub fn holds(&self, anchor: &LineAnchor) -> bool {
        match anchor.side {
            Side::Left => self.old == Some(anchor.line),
            Side::Right => self.new == Some(anchor.line),
        }
    }
}

/// One hunk of a diff: its "Lines a–b" title and its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub title: String,
    pub lines: Vec<DiffLine>,
}

fn range(text: &str) -> Option<(u64, u64)> {
    match text.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((text.parse().ok()?, 1)),
    }
}

fn header(line: &str) -> Option<(u64, u64, u64)> {
    let mut parts = line.strip_prefix("@@ -")?.split(' ');
    let (old, _) = range(parts.next()?)?;
    let (new, count) = range(parts.next()?.strip_prefix('+')?)?;
    Some((old, new, count))
}

/// The hunks of a unified patch. Lines before the first hunk header are left out.
pub fn parse_patch(patch: &str) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let (mut old, mut new) = (0_u64, 0_u64);
    for line in patch.lines().take(DIFF_LINES_MAX) {
        if let Some((old_start, new_start, count)) = header(line) {
            (old, new) = (old_start, new_start);
            let end = new_start.saturating_add(count.saturating_sub(1));
            hunks.push(Hunk {
                title: format!("Lines {new_start}–{end}"),
                lines: Vec::new(),
            });
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        let (kind, text) = match line.chars().next() {
            Some('+') => (LineKind::Added, &line[1..]),
            Some('-') => (LineKind::Removed, &line[1..]),
            Some(' ') => (LineKind::Same, &line[1..]),
            None => (LineKind::Same, ""),
            _ => continue,
        };
        let row = DiffLine {
            kind,
            old: (kind != LineKind::Added).then_some(old),
            new: (kind != LineKind::Removed).then_some(new),
            text: text.to_string(),
            dark: Vec::new(),
            light: Vec::new(),
        };
        old = old.saturating_add(u64::from(kind != LineKind::Added));
        new = new.saturating_add(u64::from(kind != LineKind::Removed));
        hunk.lines.push(row);
    }
    hunks
}

/// Fills the syntax colours of every line. The old and the new version of a hunk are each read as one run of code.
pub fn colour(path: &str, hunks: &mut [Hunk]) {
    let language = language_for_path(path);
    for dark in [true, false] {
        for hunk in hunks.iter_mut() {
            for skipped in [LineKind::Removed, LineKind::Added] {
                let side: Vec<usize> = (0..hunk.lines.len())
                    .filter(|at| hunk.lines[*at].kind != skipped)
                    .collect();
                let text: Vec<String> =
                    side.iter().map(|at| hunk.lines[*at].text.clone()).collect();
                let mut highlighter = SyntaxHighlighter::new(language, dark);
                highlighter.update(&text, 0);
                for (row, at) in side.into_iter().enumerate() {
                    let spans = highlighter.spans(row).to_vec();
                    let line = &mut hunk.lines[at];
                    if dark {
                        line.dark = spans;
                    } else {
                        line.light = spans;
                    }
                }
            }
        }
    }
}

/// A run of characters, from and to.
pub type Mark = Option<(usize, usize)>;

/// The changed middle of two similar lines: between their shared start and shared end. Lines sharing almost nothing are
/// a rewrite and are not marked.
pub fn changed_ranges(before: &str, after: &str) -> (Mark, Mark) {
    let before: Vec<char> = before.chars().collect();
    let after: Vec<char> = after.chars().collect();
    let start = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let (mut end_before, mut end_after) = (before.len(), after.len());
    while end_before > start && end_after > start && before[end_before - 1] == after[end_after - 1]
    {
        end_before -= 1;
        end_after -= 1;
    }
    let shared = start + (before.len() - end_before);
    if shared * 5 < before.len().min(after.len()) {
        return (None, None);
    }
    let range = |end: usize| (end > start).then_some((start, end));
    (range(end_before), range(end_after))
}

/// One side of a side-by-side row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitSide<'a> {
    pub line: &'a DiffLine,
    pub mark: Mark,
}

/// Old on the left, new on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitRow<'a> {
    pub left: Option<SplitSide<'a>>,
    pub right: Option<SplitSide<'a>>,
}

/// Pairs each run of removed lines with the added lines that follow it, row by row.
pub fn split_rows(hunk: &Hunk) -> Vec<SplitRow<'_>> {
    let plain = |line| Some(SplitSide { line, mark: None });
    let mut rows = Vec::new();
    let mut lines = hunk.lines.iter().peekable();
    while let Some(first) = lines.peek().copied() {
        if first.kind == LineKind::Same {
            lines.next();
            rows.push(SplitRow {
                left: plain(first),
                right: plain(first),
            });
            continue;
        }
        let mut removed = Vec::new();
        while let Some(line) = lines.next_if(|line| line.kind == LineKind::Removed) {
            removed.push(line);
        }
        let mut added = Vec::new();
        while let Some(line) = lines.next_if(|line| line.kind == LineKind::Added) {
            added.push(line);
        }
        for row in 0..removed.len().max(added.len()) {
            let (left, right) = (removed.get(row).copied(), added.get(row).copied());
            let (before, after) = match (left, right) {
                (Some(left), Some(right)) => changed_ranges(&left.text, &right.text),
                _ => (None, None),
            };
            rows.push(SplitRow {
                left: left.map(|line| SplitSide { line, mark: before }),
                right: right.map(|line| SplitSide { line, mark: after }),
            });
        }
    }
    rows
}

/// Where a draft goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Overall,
    Line(LineAnchor),
    /// A reply to a thread, by the provider's id.
    Reply(String),
}

/// A comment written and not yet sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub target: Target,
    pub text: String,
    /// The commit a line draft was written on.
    pub head_sha: String,
}

/// What waits for the person's yes before it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirm {
    Submit(ReviewVote),
    Resolve(String),
    Rerun(String),
}

/// Whether a thread can be replied to or resolved: GitHub's plain comments and review bodies cannot.
pub fn actionable(provider: Option<ProviderKind>, id: &str) -> bool {
    let plain = id
        .strip_prefix("issue-")
        .or_else(|| id.strip_prefix("review-"))
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()));
    !id.is_empty() && !(provider != Some(ProviderKind::Azure) && plain)
}

/// The label of a vote's button and confirm.
pub fn vote_label(vote: ReviewVote) -> &'static str {
    match vote {
        ReviewVote::Approve => "Approve",
        ReviewVote::RequestChanges => "Request changes",
        ReviewVote::Comment => "Submit review",
    }
}

/// Why the review cannot be submitted with this vote, if it cannot.
pub fn submit_problem(
    provider: Option<ProviderKind>,
    vote: ReviewVote,
    drafts: &[Draft],
) -> Option<&'static str> {
    let only_replies = drafts
        .iter()
        .all(|draft| matches!(draft.target, Target::Reply(_)));
    (vote == ReviewVote::RequestChanges && provider != Some(ProviderKind::Azure) && only_replies)
        .then_some(REQUEST_CHANGES_TEXT)
}

fn line_comment(draft: &Draft) -> Option<LineComment> {
    match &draft.target {
        Target::Line(anchor) => Some(LineComment {
            anchor: anchor.clone(),
            text: draft.text.clone(),
        }),
        _ => None,
    }
}

/// The writes a submit makes, in order, each with the drafts it carries. GitHub takes the overall comment and line
/// comments in one review; Azure DevOps takes them one by one and the vote after. Replies come last.
pub fn submit_plan(
    provider: Option<ProviderKind>,
    vote: ReviewVote,
    head_sha: &str,
    drafts: &[Draft],
) -> Vec<(DevopsAction, Vec<Draft>)> {
    let head = (!head_sha.is_empty()).then(|| head_sha.to_string());
    let review = |vote, text: String, comments, head_sha: Option<String>| DevopsAction::Review {
        vote,
        text,
        comments,
        head_sha,
    };
    let posted: Vec<&Draft> = drafts
        .iter()
        .filter(|draft| !matches!(draft.target, Target::Reply(_)))
        .collect();
    let mut plan = Vec::new();
    if provider == Some(ProviderKind::Azure) {
        for draft in &posted {
            let text = match draft.target {
                Target::Overall => draft.text.clone(),
                _ => String::new(),
            };
            let comments = line_comment(draft).into_iter().collect();
            let action = review(ReviewVote::Comment, text, comments, head.clone());
            plan.push((action, vec![(*draft).clone()]));
        }
        if vote != ReviewVote::Comment {
            plan.push((review(vote, String::new(), Vec::new(), None), Vec::new()));
        }
    } else if !posted.is_empty() || vote != ReviewVote::Comment {
        let text = posted
            .iter()
            .find(|draft| draft.target == Target::Overall)
            .map(|draft| draft.text.clone())
            .unwrap_or_default();
        let comments = posted
            .iter()
            .filter_map(|draft| line_comment(draft))
            .collect();
        let carried = posted.iter().map(|draft| (*draft).clone()).collect();
        plan.push((review(vote, text, comments, head), carried));
    }
    for draft in drafts {
        if let Target::Reply(thread) = &draft.target {
            let action = DevopsAction::Reply {
                thread_id: thread.clone(),
                text: draft.text.clone(),
            };
            plan.push((action, vec![draft.clone()]));
        }
    }
    plan
}

/// The drafts left after a send: exactly what was sent goes; a draft changed since then stays.
pub fn without_sent(drafts: &[Draft], sent: &[Draft]) -> Vec<Draft> {
    drafts
        .iter()
        .filter(|draft| !sent.contains(draft))
        .cloned()
        .collect()
}

/// What the person did on the review screen, or what came back from a send.
#[derive(Clone, Debug)]
pub enum ReviewMsg {
    SelectFile(String),
    /// Show the diff side by side, or unified.
    Split(bool),
    /// Move the keyboard's line cursor over the changed lines.
    MoveLine(i32),
    /// Comment on the line under the keyboard's cursor.
    CommentHere,
    /// Go to the next or previous thread, wrapping round.
    StepThread(i32),
    /// Read a pull request that did not open again.
    Retry,
    /// The pointer came over a changed line.
    Hover(LineAnchor),
    /// The pointer left a changed line.
    Unhover(LineAnchor),
    /// Open the comment box for a target.
    Compose(Target),
    Edit(text_editor::Action),
    SaveDraft,
    CancelDraft,
    Discard(Target),
    ToggleThread(String),
    AskSubmit(ReviewVote),
    AskResolve(String),
    AskRerun(String),
    Confirm,
    Cancel,
    /// Start an agent on one thread.
    FixThread(String),
    OpenInBrowser,
    Sent {
        folder: String,
        number: u64,
        request: u64,
        sent: Vec<Draft>,
        result: Result<(), String>,
    },
}
