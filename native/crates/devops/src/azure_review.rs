//! Azure review writes and thread reads: replies, threads, votes, resolutions and the thread-derived counts.

use crate::azure::{AzureProvider, MERGE_STATUSES};
use crate::azure_types::{AzureComment, AzurePr, AzureThread};
use crate::model::{LineAnchor, LineComment, ReviewComment, ReviewThread, ReviewVote};
use crate::provider::{encode_component as encode, DevopsError};
use serde_json::{json, Map, Value};

impl<'a> AzureProvider<'a> {
    /// Maps one Azure thread to a review thread, or None when it is deleted, empty or only system messages.
    pub(crate) fn thread_of(thread: &AzureThread) -> Option<ReviewThread> {
        let comments: Vec<&AzureComment> = thread
            .comments
            .iter()
            .filter(|c| !c.is_deleted && c.comment_type.as_deref() != Some("system"))
            .collect();
        if thread.is_deleted || comments.is_empty() {
            return None;
        }
        let anchor = thread.thread_context.as_ref().and_then(|context| {
            let line = context
                .right_file_start
                .as_ref()
                .or(context.left_file_start.as_ref())
                .map(|p| p.line)?;
            let path = context.file_path.as_deref()?;
            if line == 0 || path.is_empty() {
                return None;
            }
            let side = if context.right_file_start.is_some() {
                crate::model::Side::Right
            } else {
                crate::model::Side::Left
            };
            Some(LineAnchor {
                path: path.trim_start_matches('/').to_owned(),
                line,
                side,
            })
        });
        Some(ReviewThread {
            id: thread.id.to_string(),
            resolved: MERGE_STATUSES.contains(&thread.status.as_str()),
            anchor,
            outdated: false,
            comments: comments
                .iter()
                .map(|comment| ReviewComment {
                    id: comment.id.to_string(),
                    text: comment.content.clone().unwrap_or_default(),
                    author: comment
                        .author
                        .as_ref()
                        .and_then(|a| a.display_name.clone().or(a.provider_display_name.clone()))
                        .unwrap_or_default(),
                    date: comment.published_date.clone(),
                })
                .collect(),
        })
    }

    /// Replies to a thread as its first comment's child. `validated` is the thread the caller already read.
    pub(crate) fn reply(
        &self,
        id: u64,
        thread: &str,
        text: &str,
        validated: Option<&ReviewThread>,
    ) -> Result<(), DevopsError> {
        let record = match validated {
            Some(record) => Some(record.clone()),
            None => self.get_thread(id, thread)?,
        };
        let parent = record
            .as_ref()
            .and_then(|r| r.comments.first())
            .and_then(|c| c.id.parse::<u64>().ok())
            .filter(|id| *id > 0);
        let Some(parent) = parent else {
            return Err(DevopsError::unavailable(
                "This thread no longer has a reply target.",
            ));
        };
        let _: Value = self.api(
            &format!("{}/threads/{}/comments", self.pr_path(id), encode(thread)),
            "POST",
            Some(&json!({ "parentCommentId": parent, "content": text, "commentType": 1 })),
        )?;
        Ok(())
    }

    /// Starts a thread on a line of the diff, or at the pull request level when there is no anchor.
    pub(crate) fn start_thread(
        &self,
        id: u64,
        anchor: Option<&LineAnchor>,
        text: &str,
    ) -> Result<(), DevopsError> {
        let mut body = json!({ "comments": [{ "parentCommentId": 0, "content": text, "commentType": 1 }], "status": 1 });
        if let Some(anchor) = anchor {
            let position = json!({ "line": anchor.line, "offset": 1 });
            let (start, end) = match anchor.side {
                crate::model::Side::Right => ("rightFileStart", "rightFileEnd"),
                crate::model::Side::Left => ("leftFileStart", "leftFileEnd"),
            };
            let mut context = Map::new();
            context.insert("filePath".to_owned(), json!(format!("/{}", anchor.path)));
            context.insert(start.to_owned(), position.clone());
            context.insert(end.to_owned(), position);
            body["threadContext"] = Value::Object(context);
        }
        let _: Value = self.api(
            &format!("{}/threads", self.pr_path(id)),
            "POST",
            Some(&body),
        )?;
        Ok(())
    }

    /// Votes, then posts the overall text and each line comment. A moved head is refused before anything is posted.
    pub(crate) fn review(
        &self,
        id: u64,
        vote: ReviewVote,
        text: &str,
        comments: &[LineComment],
        head_sha: Option<&str>,
    ) -> Result<(), DevopsError> {
        if let (false, Some(head)) = (comments.is_empty(), head_sha) {
            let pull: AzurePr = self.api(&self.pr_path(id), "GET", None)?;
            if pull
                .last_merge_source_commit
                .as_ref()
                .map(|commit| commit.commit_id.as_str())
                != Some(head)
            {
                return Err(DevopsError::unavailable(
                    "The PR changed. Check the new diff before submitting line comments.",
                ));
            }
        }
        if vote != ReviewVote::Comment {
            let user = self.user()?;
            let value = match vote {
                ReviewVote::Approve => 10,
                _ => -10,
            };
            let _: Value = self.api(
                &format!("{}/reviewers/{}", self.pr_path(id), encode(&user.id)),
                "PUT",
                Some(&json!({ "vote": value })),
            )?;
        }
        if !text.is_empty() {
            self.start_thread(id, None, text)?;
        }
        for comment in comments {
            self.start_thread(id, Some(&comment.anchor), &comment.text)?;
        }
        Ok(())
    }

    /// One review thread by id, or None when the id is not a thread number or the thread is gone.
    pub(crate) fn get_thread(
        &self,
        id: u64,
        thread: &str,
    ) -> Result<Option<ReviewThread>, DevopsError> {
        if thread.is_empty() || !thread.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(None);
        }
        let raw: AzureThread = self.api(
            &format!("{}/threads/{}", self.pr_path(id), encode(thread)),
            "GET",
            None,
        )?;
        Ok(Self::thread_of(&raw))
    }

    /// Resolves a thread.
    pub(crate) fn resolve(&self, id: u64, thread: &str) -> Result<(), DevopsError> {
        let _: Value = self.api(
            &format!("{}/threads/{}", self.pr_path(id), encode(thread)),
            "PATCH",
            Some(&json!({ "status": "fixed" })),
        )?;
        Ok(())
    }
}

pub(crate) fn count_comments(threads: &[ReviewThread]) -> u64 {
    threads
        .iter()
        .map(|thread| crate::github::count_u64(thread.comments.len()))
        .sum()
}

/// True when I commented somewhere and every thread I took part in ends with my comment.
pub(crate) fn last_word_is_mine(threads: &[ReviewThread], me: Option<&str>) -> bool {
    let Some(me) = me.filter(|name| !name.is_empty()) else {
        return false;
    };
    let mine: Vec<&ReviewThread> = threads
        .iter()
        .filter(|thread| thread.comments.iter().any(|c| c.author == me))
        .collect();
    !mine.is_empty()
        && mine
            .iter()
            .all(|thread| thread.comments.last().is_some_and(|c| c.author == me))
}

/// The comments others wrote after my last comment, in open threads.
pub(crate) fn unread_count(threads: &[ReviewThread], me: Option<&str>) -> u64 {
    let count: usize = threads
        .iter()
        .filter(|thread| !thread.resolved)
        .map(|thread| {
            let start = thread
                .comments
                .iter()
                .rposition(|c| Some(c.author.as_str()) == me)
                .map_or(0, |index| index + 1);
            thread.comments[start..]
                .iter()
                .filter(|c| Some(c.author.as_str()) != me)
                .count()
        })
        .sum();
    crate::github::count_u64(count)
}
