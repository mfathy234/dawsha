//! What the Board showed last, kept on disk so the page can be drawn at once. Only what a row draws: no
//! descriptions, no comments, no errors and no sign-in data.

use crate::team_board_ui::{BoardProject, TeamBoardData};
use dawsha_devops::model::{
    BoardScope, PipelineStatus, ProviderKind, PullRequest, Reviewer, ReviewerVote, WorkItem,
};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

const FILE: &str = "board-cache.json";
const PULLS_FILE: &str = "pulls-cache.json";
const VERSION: u64 = 1;
const MOST_BYTES: u64 = 4 * 1024 * 1024;
const MOST_PROJECTS: usize = 40;
const MOST_ROWS: usize = 200;

pub fn cache_path() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join(FILE)
}

/// The same for the Work page's Pull requests list.
pub fn pulls_path() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join(PULLS_FILE)
}

fn status_word(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Failed => "failed",
        PipelineStatus::Passed => "passed",
        PipelineStatus::Running => "running",
        PipelineStatus::Unknown => "unknown",
    }
}

fn status_of(word: &str) -> PipelineStatus {
    match word {
        "failed" => PipelineStatus::Failed,
        "passed" => PipelineStatus::Passed,
        "running" => PipelineStatus::Running,
        _ => PipelineStatus::Unknown,
    }
}

fn vote_word(vote: ReviewerVote) -> &'static str {
    match vote {
        ReviewerVote::Approve => "approve",
        ReviewerVote::RequestChanges => "changes",
        ReviewerVote::Comment => "comment",
        ReviewerVote::Waiting => "waiting",
        ReviewerVote::WaitingForAuthor => "author",
    }
}

fn vote_of(word: &str) -> ReviewerVote {
    match word {
        "approve" => ReviewerVote::Approve,
        "changes" => ReviewerVote::RequestChanges,
        "comment" => ReviewerVote::Comment,
        "author" => ReviewerVote::WaitingForAuthor,
        _ => ReviewerVote::Waiting,
    }
}

fn pull_value(pull: &PullRequest) -> Value {
    let reviewers: Vec<Value> = pull
        .reviewers
        .iter()
        .map(|reviewer| json!([reviewer.name, vote_word(reviewer.vote), reviewer.is_me]))
        .collect();
    json!({
        "id": pull.id,
        "title": pull.title,
        "url": pull.url,
        "author": pull.author,
        "mine": pull.is_mine,
        "branch": pull.branch,
        "target": pull.target,
        "head": pull.head_sha,
        "build": status_word(pull.pipeline),
        "reviewers": reviewers,
        "waiting": pull.waiting_on_me,
        "comments": pull.new_comments,
        "last_mine": pull.last_comment_by_me,
        "unread": pull.unread_since_mine,
        "items": pull.work_items,
    })
}

fn item_value(item: &WorkItem) -> Value {
    json!({
        "id": item.id,
        "title": item.title,
        "state": item.state,
        "type": item.item_type,
        "iteration": item.iteration,
        "url": item.url,
        "assigned": item.assigned_to,
        "mine": item.mine,
        "pulls": item.pull_requests,
    })
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}

fn flag(value: &Value, key: &str) -> bool {
    value[key].as_bool().unwrap_or(false)
}

fn number(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}

fn numbers(value: &Value, key: &str) -> Vec<u64> {
    value[key]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

fn list<'a>(value: &'a Value, key: &str, most: usize) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten().take(most)
}

fn pull_of(value: &Value) -> Option<PullRequest> {
    Some(PullRequest {
        id: value["id"].as_u64()?,
        title: text(value, "title"),
        url: text(value, "url"),
        description: String::new(),
        author: text(value, "author"),
        is_mine: flag(value, "mine"),
        branch: text(value, "branch"),
        target: text(value, "target"),
        head_sha: text(value, "head"),
        pipeline: status_of(&text(value, "build")),
        reviewers: list(value, "reviewers", MOST_ROWS)
            .map(|reviewer| Reviewer {
                name: reviewer[0].as_str().unwrap_or_default().to_string(),
                vote: vote_of(reviewer[1].as_str().unwrap_or_default()),
                is_me: reviewer[2].as_bool().unwrap_or(false),
            })
            .collect(),
        waiting_on_me: flag(value, "waiting"),
        new_comments: number(value, "comments"),
        last_comment_by_me: flag(value, "last_mine"),
        unread_since_mine: number(value, "unread"),
        notices: Vec::new(),
        work_items: numbers(value, "items"),
    })
}

fn item_of(value: &Value) -> Option<WorkItem> {
    let optional = |key: &str| value[key].as_str().map(str::to_string);
    Some(WorkItem {
        id: value["id"].as_u64()?,
        title: text(value, "title"),
        state: text(value, "state"),
        item_type: optional("type"),
        iteration: optional("iteration"),
        url: optional("url"),
        assigned_to: optional("assigned"),
        mine: value["mine"].as_bool(),
        pull_requests: numbers(value, "pulls"),
        ..WorkItem::default()
    })
}

fn scope_word(scope: BoardScope) -> &'static str {
    match scope {
        BoardScope::Sprint => "sprint",
        BoardScope::Open => "open",
    }
}

/// The file's text for what the Board shows now.
pub fn encode(data: &TeamBoardData, scope: BoardScope) -> String {
    let projects: Vec<Value> = data
        .projects
        .iter()
        .take(MOST_PROJECTS)
        .map(|project| {
            json!({
                "id": project.id,
                "name": project.name,
                "folder": project.folder,
                "github": project.provider == ProviderKind::Github,
                "prs": project.prs.iter().take(MOST_ROWS).map(pull_value).collect::<Vec<_>>(),
                "items": project.items.iter().take(MOST_ROWS).map(item_value).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "version": VERSION, "scope": scope_word(scope), "projects": projects }).to_string()
}

/// What a kept file holds for this scope; None when it is not one. Stories of another scope are left out.
pub fn decode(source: &str, scope: BoardScope) -> Option<TeamBoardData> {
    let value: Value = serde_json::from_str(source).ok()?;
    if value["version"].as_u64() != Some(VERSION) {
        return None;
    }
    let same_scope = value["scope"].as_str() == Some(scope_word(scope));
    let projects = list(&value, "projects", MOST_PROJECTS)
        .map(|project| BoardProject {
            id: text(project, "id"),
            name: text(project, "name"),
            folder: text(project, "folder"),
            provider: if flag(project, "github") {
                ProviderKind::Github
            } else {
                ProviderKind::Azure
            },
            prs: list(project, "prs", MOST_ROWS)
                .filter_map(pull_of)
                .collect(),
            items: list(project, "items", if same_scope { MOST_ROWS } else { 0 })
                .filter_map(item_of)
                .collect(),
            deployments: Vec::new(),
            error: None,
        })
        .collect();
    Some(TeamBoardData {
        projects,
        error: None,
        note: None,
    })
}

pub fn read(path: &Path, scope: BoardScope) -> Option<TeamBoardData> {
    let mut source = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MOST_BYTES)
        .read_to_string(&mut source)
        .ok()?;
    decode(&source, scope)
}

/// Replaces the file in one step, so a reader never sees half of it. A cache that cannot be written is not an error
/// the person can act on: the next visit reads the providers.
pub fn write(path: &Path, content: &str) {
    let Some(folder) = path.parent() else {
        return;
    };
    let part = path.with_extension("part");
    let kept = std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&part, content))
        .and_then(|()| std::fs::rename(&part, path));
    if let Err(error) = kept {
        eprintln!("The Board cache was not written: {}", error.kind());
    }
}
