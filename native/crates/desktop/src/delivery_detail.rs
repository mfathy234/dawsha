//! The read-only pull request detail the Delivery page opens for a row: the byline, the pipeline and reviewer sentences, the
//! description, the checks and the review conversation. The words follow Electron's review view. Pure, so it is tested
//! without a window or a provider.

use crate::delivery_ui::provider_text;
use dawsha_devops::model::{
    PipelineStatus, ProviderKind, PullRequestDetail, ReviewThread, Reviewer, ReviewerVote,
};

/// The sentence shown while the pull request is read.
pub const LOADING_DETAIL: &str = "Loading pull request…";

/// One check or pipeline of the pull request, with its status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLine {
    pub name: String,
    pub status: PipelineStatus,
}

/// One comment in a conversation thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentLine {
    pub author: String,
    pub date: String,
    pub text: String,
}

/// One review thread: where it sits, whether it is resolved, and its comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadBlock {
    pub heading: String,
    pub resolved: bool,
    pub comments: Vec<CommentLine>,
}

/// What the detail page shows for one pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailView {
    pub url: String,
    pub number: u64,
    pub title: String,
    pub byline: String,
    pub pipeline: String,
    pub pipeline_status: PipelineStatus,
    pub reviewers: String,
    pub description: String,
    pub notices: Vec<String>,
    pub checks: Vec<CheckLine>,
    pub threads: Vec<ThreadBlock>,
    pub new_comments: u64,
}

/// The detail page's state for the row it was opened from: the read in flight, the view, or the failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetailPane {
    pub folder: String,
    pub number: u64,
    pub provider: Option<ProviderKind>,
    pub view: Option<DetailView>,
    pub error: Option<String>,
}

impl DetailPane {
    /// The pane for a row whose detail is being read.
    pub fn loading(folder: &str, number: u64, provider: Option<ProviderKind>) -> Self {
        Self {
            folder: folder.to_string(),
            number,
            provider,
            view: None,
            error: None,
        }
    }
}

/// Joins names as a sentence: "Ana", "Ana and Ben", "Ana, Ben and Cy", or "Ana, Ben and 2 others" past `max` names.
pub fn join_names(names: &[String], max: usize) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        _ if names.len() > max => format!(
            "{} and {} others",
            names[..max.max(2) - 1].join(", "),
            names.len() + 1 - max.max(2)
        ),
        _ => match names.split_last() {
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => String::new(),
        },
    }
}

fn reviewer_name(reviewer: &Reviewer) -> String {
    if reviewer.is_me {
        "You".to_string()
    } else if reviewer.name.is_empty() {
        "Someone".to_string()
    } else {
        reviewer.name.clone()
    }
}

fn vote_phrase(vote: ReviewerVote) -> Option<&'static str> {
    match vote {
        ReviewerVote::Approve => Some("approved"),
        ReviewerVote::RequestChanges => Some("asked for changes"),
        ReviewerVote::Comment => Some("commented"),
        ReviewerVote::WaitingForAuthor => Some("is waiting for the author"),
        ReviewerVote::Waiting => None,
    }
}

/// One sentence about the reviewers, the way a teammate would say it. "No reviewers yet" when nobody is asked.
pub fn review_sentence(reviewers: &[Reviewer]) -> String {
    if reviewers.is_empty() {
        return "No reviewers yet".to_string();
    }
    let order = [
        ReviewerVote::RequestChanges,
        ReviewerVote::Approve,
        ReviewerVote::WaitingForAuthor,
        ReviewerVote::Comment,
    ];
    let mut parts: Vec<String> = order
        .into_iter()
        .filter_map(|vote| {
            let names: Vec<String> = reviewers
                .iter()
                .filter(|reviewer| reviewer.vote == vote)
                .map(reviewer_name)
                .collect();
            let phrase = vote_phrase(vote)?;
            (!names.is_empty()).then(|| format!("{} {phrase}", join_names(&names, 3)))
        })
        .collect();
    let waiting: Vec<&Reviewer> = reviewers
        .iter()
        .filter(|reviewer| reviewer.vote == ReviewerVote::Waiting)
        .collect();
    if waiting.iter().any(|reviewer| reviewer.is_me) {
        parts.insert(0, "Your review is requested".to_string());
    }
    let others: Vec<String> = waiting
        .iter()
        .filter(|reviewer| !reviewer.is_me)
        .map(|reviewer| reviewer_name(reviewer))
        .collect();
    if !others.is_empty() {
        parts.push(format!("waiting on {}", join_names(&others, 3)));
    }
    capitalize(&parts.join(" · "))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The sentence for a pipeline status, as the detail page shows it.
pub fn pipeline_sentence(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Failed => "The pipeline failed",
        PipelineStatus::Passed => "Checks passed",
        PipelineStatus::Running => "Checks are running",
        PipelineStatus::Unknown => "No pipeline has run",
    }
}

/// Where a thread sits: its line, or the older version of its line, or nothing for a conversation on the whole pull request.
pub fn thread_location(thread: &ReviewThread) -> String {
    match (&thread.anchor, thread.outdated) {
        (Some(anchor), true) => format!("on an older version of {}:{}", anchor.path, anchor.line),
        (Some(anchor), false) => format!("on line {}", anchor.line),
        (None, _) => String::new(),
    }
}

fn thread_block(thread: &ReviewThread) -> ThreadBlock {
    let location = thread_location(thread);
    let author = thread
        .comments
        .first()
        .map(|comment| comment.author.clone())
        .filter(|author| !author.is_empty())
        .unwrap_or_else(|| "someone".to_string());
    let heading = [format!("Thread by {author}"), location]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    ThreadBlock {
        heading,
        resolved: thread.resolved,
        comments: thread
            .comments
            .iter()
            .map(|comment| CommentLine {
                author: if comment.author.is_empty() {
                    "Someone".to_string()
                } else {
                    comment.author.clone()
                },
                date: comment.date.clone(),
                text: comment.text.clone(),
            })
            .collect(),
    }
}

/// The byline under the title: who wants to merge which branch into which, and the number and provider.
pub fn byline(detail: &PullRequestDetail, provider: Option<ProviderKind>) -> String {
    let pull = &detail.pull;
    let author = if pull.author.is_empty() {
        "Someone"
    } else {
        pull.author.as_str()
    };
    let source = match provider {
        Some(kind) => format!(" · #{} on {}", pull.id, provider_text(kind)),
        None => format!(" · #{}", pull.id),
    };
    format!(
        "{author} wants to merge {} into {}{source}",
        pull.branch, pull.target
    )
}

/// The detail view of one pull request, read from its provider.
pub fn detail_view(detail: &PullRequestDetail, provider: Option<ProviderKind>) -> DetailView {
    let pull = &detail.pull;
    DetailView {
        url: pull.url.clone(),
        number: pull.id,
        title: pull.title.clone(),
        byline: byline(detail, provider),
        pipeline: pipeline_sentence(pull.pipeline).to_string(),
        pipeline_status: pull.pipeline,
        reviewers: review_sentence(&pull.reviewers),
        description: pull.description.clone(),
        notices: pull.notices.clone(),
        checks: detail
            .pipelines
            .iter()
            .map(|pipeline| CheckLine {
                name: pipeline.name.clone(),
                status: pipeline.status,
            })
            .collect(),
        threads: detail.threads.iter().map(thread_block).collect(),
        new_comments: pull.new_comments,
    }
}
