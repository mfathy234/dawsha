//! Review actions a window sends (reply, resolve, review, rerun): their input checks and how each one reaches a provider.

use crate::model::{
    actionable_thread, LineComment, ProviderKind, ReviewVote, REQUEST_CHANGES_TEXT,
};
use crate::provider::{DevopsError, DevopsProvider};

/// One action on a pull request, as the window sends it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DevopsAction {
    Reply {
        thread_id: String,
        text: String,
    },
    Resolve {
        thread_id: String,
    },
    Review {
        vote: ReviewVote,
        text: String,
        comments: Vec<LineComment>,
        head_sha: Option<String>,
    },
    Rerun {
        pipeline_id: String,
    },
}

const TEXT_LIMIT: usize = 32_000;
const ID_LIMIT: usize = 200;
const PATH_LIMIT: usize = 4_000;
const MAX_COMMENTS: usize = 100;

/// Whether the action's fields are well formed: sizes, required text, no NUL characters, and a head sha that looks like a commit.
pub fn validate_action(action: &DevopsAction) -> bool {
    match action {
        DevopsAction::Reply { thread_id, text } => {
            text_ok(thread_id, ID_LIMIT, true) && text_ok(text, TEXT_LIMIT, true)
        }
        DevopsAction::Resolve { thread_id } => text_ok(thread_id, ID_LIMIT, true),
        DevopsAction::Rerun { pipeline_id } => text_ok(pipeline_id, ID_LIMIT, true),
        DevopsAction::Review {
            vote,
            text,
            comments,
            head_sha,
        } => {
            text_ok(text, TEXT_LIMIT, false)
                && comments.len() <= MAX_COMMENTS
                && comments.iter().all(valid_comment)
                && head_sha.as_deref().is_none_or(is_commit_sha)
                && (*vote != ReviewVote::Comment || !text.trim().is_empty() || !comments.is_empty())
        }
    }
}

fn valid_comment(comment: &LineComment) -> bool {
    text_ok(&comment.anchor.path, PATH_LIMIT, true)
        && comment.anchor.line > 0
        && text_ok(&comment.text, TEXT_LIMIT, true)
}

fn text_ok(value: &str, limit: usize, required: bool) -> bool {
    value.chars().count() <= limit
        && !value.contains('\0')
        && (!required || !value.trim().is_empty())
}

fn is_commit_sha(value: &str) -> bool {
    (40..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Runs one action against a provider. Threads and pipelines are checked against the pull request first.
pub fn apply_action(
    provider: &dyn DevopsProvider,
    pr_id: u64,
    action: &DevopsAction,
) -> Result<(), DevopsError> {
    match action {
        DevopsAction::Review {
            vote,
            text,
            comments,
            head_sha,
        } => {
            if provider.kind() == ProviderKind::Github
                && *vote == ReviewVote::RequestChanges
                && text.trim().is_empty()
                && comments.is_empty()
            {
                return Err(DevopsError::unavailable(REQUEST_CHANGES_TEXT));
            }
            provider.submit_review(pr_id, *vote, text, comments, head_sha.as_deref())
        }
        DevopsAction::Reply { thread_id, text } => {
            let thread = thread_for(provider, pr_id, thread_id)?;
            provider.reply_to_thread(pr_id, &thread.id, text, Some(&thread))
        }
        DevopsAction::Resolve { thread_id } => {
            let thread = thread_for(provider, pr_id, thread_id)?;
            provider.resolve_thread(pr_id, &thread.id)
        }
        DevopsAction::Rerun { pipeline_id } => {
            if provider.kind() == ProviderKind::Github {
                let known = provider.list_pipelines_for_pr(pr_id)?;
                if !known
                    .iter()
                    .any(|pipeline| pipeline.id == *pipeline_id && pipeline.rerunnable)
                {
                    return Err(DevopsError::unavailable(
                        "This pipeline run is no longer available.",
                    ));
                }
            }
            provider.rerun_pipeline(pr_id, pipeline_id)
        }
    }
}

fn thread_for(
    provider: &dyn DevopsProvider,
    pr_id: u64,
    thread_id: &str,
) -> Result<crate::model::ReviewThread, DevopsError> {
    let found = if actionable_thread(provider.kind(), thread_id) {
        provider.get_thread(pr_id, thread_id)?
    } else {
        None
    };
    found.ok_or_else(|| {
        DevopsError::unavailable("This thread is no longer available for review actions.")
    })
}
