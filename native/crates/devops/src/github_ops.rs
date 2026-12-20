//! GitHub review threads, review submission, pipelines, work items and deployments, and the DevopsProvider impl for GitHub.

use crate::azure_cli::now_ms;
use crate::github::GithubProvider;
use crate::github_types::*;
use crate::model::{
    criteria_from_body, AccountStatus, BoardScope, Deployment, LineAnchor, LineComment, Pipeline,
    ProviderKind, PullRequest, PullRequestDetail, ReviewComment, ReviewThread, ReviewVote, Side,
    WorkItem, REQUEST_CHANGES_TEXT,
};
use crate::provider::{encode_component as encode, DevopsError, DevopsProvider};
use serde_json::{json, Map, Value};

impl GithubProvider<'_> {
    fn comment_of(comment: &GhComment) -> ReviewComment {
        ReviewComment {
            id: comment.database_id.to_string(),
            author: author_name(&comment.author),
            text: comment.body.clone(),
            date: comment.created_at.clone(),
        }
    }

    /// The inline threads of a pull request, or only the thread `thread_id` when one is named.
    fn inline_threads(
        &self,
        id: u64,
        thread_id: Option<&str>,
    ) -> Result<Vec<ReviewThread>, DevopsError> {
        let mut threads = Vec::new();
        let mut cursor: Option<String> = None;
        let comments_first = if thread_id.is_some() { 1 } else { 100 };
        loop {
            let fields = format!(
                "pullRequest(number:$id) {{ reviewThreads(first:50,after:$cursor) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ id path line originalLine diffSide isResolved comments(first:{comments_first}) {{ nodes {{ databaseId author {{ login }} body createdAt }} }} }} }} }}"
            );
            let data: ThreadsPull = self.repo_graph(
                &fields,
                ",$id:Int!,$cursor:String",
                json!({ "id": id, "cursor": cursor }),
            )?;
            let connection = data.pull_request.review_threads;
            for thread in &connection.nodes {
                if thread_id.is_some_and(|wanted| wanted != thread.id) {
                    continue;
                }
                threads.push(review_thread_of(thread));
                if thread_id.is_some() {
                    return Ok(threads);
                }
            }
            cursor = connection.page_info.and_then(next_cursor);
            if cursor.is_none() {
                return Ok(threads);
            }
        }
    }

    fn head_sha(&self, id: u64) -> Result<String, DevopsError> {
        let head: HeadRef = self.api(&format!("{}/pulls/{id}", self.repo()), "GET", None)?;
        Ok(head.head.sha)
    }

    fn overall_threads(&self, id: u64) -> Result<Vec<(String, ReviewThread)>, DevopsError> {
        let repo = self.repo();
        let comments: Vec<RestComment> = self.pages(&format!("{repo}/issues/{id}/comments"))?;
        let reviews: Vec<RestReview> = self.pages(&format!("{repo}/pulls/{id}/reviews"))?;
        let mut dated: Vec<(String, ReviewThread)> = comments
            .into_iter()
            .map(|comment| {
                let date = comment.created_at.clone();
                (
                    date.clone(),
                    summary_thread(
                        format!("issue-{}", comment.id),
                        &comment.user,
                        comment.id,
                        comment.body.unwrap_or_default(),
                        date,
                    ),
                )
            })
            .collect();
        for review in reviews.into_iter().filter(|r| {
            r.state.as_deref() != Some("PENDING")
                && r.body.as_deref().is_some_and(|b| !b.trim().is_empty())
        }) {
            let date = review.submitted_at.clone();
            dated.push((
                date.clone(),
                summary_thread(
                    format!("review-{}", review.id),
                    &review.user,
                    review.id,
                    review.body.unwrap_or_default(),
                    date,
                ),
            ));
        }
        dated.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(dated)
    }

    fn pipeline_runs(&self, id: u64) -> Result<Vec<Pipeline>, DevopsError> {
        let sha = encode(&self.head_sha(id)?);
        let repo = self.repo();
        let runs: RunsReply = self
            .api(
                &format!("{repo}/actions/runs?head_sha={sha}&per_page=100"),
                "GET",
                None,
            )
            .unwrap_or_default();
        let checks: ChecksReply = self
            .api(
                &format!("{repo}/commits/{sha}/check-runs?per_page=100"),
                "GET",
                None,
            )
            .unwrap_or_default();
        let mut pipelines: Vec<Pipeline> = runs
            .workflow_runs
            .iter()
            .map(|run| Pipeline {
                id: run.id.to_string(),
                name: run.name.clone(),
                status: github_status(Some(run.conclusion.as_deref().unwrap_or(&run.status))),
                rerunnable: run.status == "completed",
            })
            .collect();
        for check in checks.check_runs.iter().filter(|check| {
            !runs.workflow_runs.iter().any(|run| {
                check
                    .details_url
                    .as_deref()
                    .is_some_and(|url| url.contains(&format!("/actions/runs/{}/", run.id)))
            })
        }) {
            pipelines.push(Pipeline {
                id: format!("check-{}", check.id),
                name: check.name.clone(),
                status: github_status(Some(check.conclusion.as_deref().unwrap_or(&check.status))),
                rerunnable: false,
            });
        }
        Ok(pipelines)
    }

    fn issue(item: &GhIssue) -> WorkItem {
        let body = item.body.clone().unwrap_or_default();
        WorkItem {
            id: item.number,
            title: item.title.clone(),
            state: if item.state == "open" {
                "Open".to_owned()
            } else {
                "Closed".to_owned()
            },
            criteria: criteria_from_body(&body),
            description: body,
            item_type: Some("Issue".to_owned()),
            url: item.html_url.clone(),
            ..WorkItem::default()
        }
    }

    /// Fills the iteration from the project item whose iteration covers today, when there is one.
    fn with_iteration(&self, item: WorkItem) -> WorkItem {
        let fields = "issue(number:$id) { projectItems(first:10) { nodes { fieldValues(first:30) { nodes { ... on ProjectV2ItemFieldIterationValue { title startDate duration } } } } } }";
        let data: Result<IssueRepo, DevopsError> =
            self.repo_graph(fields, ",$id:Int!", json!({ "id": item.id }));
        let now = i64::try_from(now_ms()).unwrap_or(i64::MAX);
        let current = data.ok().and_then(|repo| {
            repo.issue
                .project_items
                .nodes
                .into_iter()
                .flat_map(|project| project.field_values.nodes)
                .find(|value| covers(value, now))
        });
        match current.and_then(|value| value.title) {
            Some(title) => WorkItem {
                iteration: Some(title),
                ..item
            },
            None => item,
        }
    }
}

fn author_name(author: &Option<Login>) -> String {
    author
        .as_ref()
        .map_or_else(String::new, |login| login.login.clone())
}

fn next_cursor(info: PageInfo) -> Option<String> {
    if info.has_next_page {
        info.end_cursor
    } else {
        None
    }
}

fn side_of(value: &str) -> Side {
    if value == "LEFT" {
        Side::Left
    } else {
        Side::Right
    }
}

fn review_thread_of(thread: &GhThread) -> ReviewThread {
    let line = thread.line.or(thread.original_line);
    ReviewThread {
        id: thread.id.clone(),
        outdated: thread.line.is_none(),
        anchor: line.map(|line| LineAnchor {
            path: thread.path.clone(),
            line,
            side: side_of(&thread.diff_side),
        }),
        resolved: thread.is_resolved,
        comments: thread
            .comments
            .nodes
            .iter()
            .map(GithubProvider::comment_of)
            .collect(),
    }
}

fn summary_thread(
    id: String,
    user: &Option<Login>,
    comment_id: u64,
    text: String,
    date: String,
) -> ReviewThread {
    ReviewThread {
        id,
        anchor: None,
        outdated: false,
        resolved: false,
        comments: vec![ReviewComment {
            id: comment_id.to_string(),
            author: author_name(user),
            text,
            date,
        }],
    }
}

fn event_name(vote: ReviewVote) -> &'static str {
    match vote {
        ReviewVote::Approve => "APPROVE",
        ReviewVote::RequestChanges => "REQUEST_CHANGES",
        ReviewVote::Comment => "COMMENT",
    }
}

fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

impl DevopsProvider for GithubProvider<'_> {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Github
    }

    fn status(&self) -> AccountStatus {
        GithubProvider::status(self)
    }

    fn list_my_pull_requests(&self) -> Result<Vec<PullRequest>, DevopsError> {
        self.pulls(None)
    }

    fn find_branch(&self, branch: &str) -> Result<Option<PullRequest>, DevopsError> {
        Ok(self.pulls(Some(branch))?.into_iter().next())
    }

    fn get_pull_request(
        &self,
        id: u64,
        include_files: bool,
    ) -> Result<PullRequestDetail, DevopsError> {
        self.detail(id, include_files)
    }

    fn list_threads(&self, id: u64) -> Result<Vec<ReviewThread>, DevopsError> {
        let mut threads: Vec<ReviewThread> = self
            .overall_threads(id)?
            .into_iter()
            .map(|(_, thread)| thread)
            .collect();
        threads.extend(self.inline_threads(id, None)?);
        Ok(threads)
    }

    fn get_thread(&self, id: u64, thread: &str) -> Result<Option<ReviewThread>, DevopsError> {
        Ok(self.inline_threads(id, Some(thread))?.into_iter().next())
    }

    fn reply_to_thread(
        &self,
        _id: u64,
        thread: &str,
        text: &str,
        _validated: Option<&ReviewThread>,
    ) -> Result<(), DevopsError> {
        let _: Value = self.graph(
            "mutation($id:ID!,$body:String!) { addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$id,body:$body}) { comment { id } } }",
            json!({ "id": thread, "body": text }),
        )?;
        Ok(())
    }

    fn create_thread(
        &self,
        id: u64,
        anchor: Option<&LineAnchor>,
        text: &str,
    ) -> Result<(), DevopsError> {
        let anchor = anchor
            .ok_or_else(|| DevopsError::unavailable("Line comments need a line in the diff."))?;
        let commit_id = self.head_sha(id)?;
        let body = json!({ "path": anchor.path, "line": anchor.line, "side": anchor.side.as_str(), "body": text, "commit_id": commit_id });
        let _: Value = self.api(
            &format!("{}/pulls/{id}/comments", self.repo()),
            "POST",
            Some(&body),
        )?;
        Ok(())
    }

    fn resolve_thread(&self, _id: u64, thread: &str) -> Result<(), DevopsError> {
        let _: Value = self.graph(
            "mutation($id:ID!) { resolveReviewThread(input:{threadId:$id}) { thread { id } } }",
            json!({ "id": thread }),
        )?;
        Ok(())
    }

    fn submit_review(
        &self,
        id: u64,
        vote: ReviewVote,
        text: &str,
        comments: &[LineComment],
        head_sha: Option<&str>,
    ) -> Result<(), DevopsError> {
        let request_changes = vote == ReviewVote::RequestChanges;
        if request_changes && text.trim().is_empty() && comments.is_empty() {
            return Err(DevopsError::unavailable(REQUEST_CHANGES_TEXT));
        }
        let event = event_name(vote);
        if comments.is_empty() {
            let mut body = Map::new();
            body.insert("event".to_owned(), json!(event));
            if !text.is_empty() {
                body.insert("body".to_owned(), json!(text));
            }
            let _: Value = self.api(
                &format!("{}/pulls/{id}/reviews", self.repo()),
                "POST",
                Some(&Value::Object(body)),
            )?;
            return Ok(());
        }
        let data: HeadedPullData = self.repo_graph(
            "pullRequest(number:$id) { id headRefOid }",
            ",$id:Int!",
            json!({ "id": id }),
        )?;
        if head_sha.is_some_and(|sha| sha != data.pull_request.head_ref_oid) {
            return Err(DevopsError::unavailable(
                "The PR changed. Check the new diff before submitting line comments.",
            ));
        }
        let body = match text.trim() {
            "" if request_changes => json!("See the inline review comments."),
            "" => Value::Null,
            trimmed => json!(trimmed),
        };
        let threads: Vec<Value> = comments.iter().map(|comment| json!({ "path": comment.anchor.path, "line": comment.anchor.line, "side": comment.anchor.side.as_str(), "body": comment.text })).collect();
        let mut input = json!({ "pullRequestId": data.pull_request.id, "commitOID": data.pull_request.head_ref_oid, "event": event, "threads": threads });
        if !body.is_null() {
            input["body"] = body;
        }
        let _: Value = self.graph("mutation($input:AddPullRequestReviewInput!) { addPullRequestReview(input:$input) { pullRequestReview { id } } }", json!({ "input": input }))?;
        Ok(())
    }

    fn list_pipelines_for_pr(&self, id: u64) -> Result<Vec<Pipeline>, DevopsError> {
        self.pipeline_runs(id)
    }

    fn rerun_pipeline(&self, _id: u64, pipeline: &str) -> Result<(), DevopsError> {
        if !is_digits(pipeline) {
            return Err(DevopsError::unavailable(
                "This check cannot be rerun from Dawsha.",
            ));
        }
        let _: Value = self.api(
            &format!("{}/actions/runs/{pipeline}/rerun", self.repo()),
            "POST",
            None,
        )?;
        Ok(())
    }

    fn my_work_items(&self) -> Result<Vec<WorkItem>, DevopsError> {
        let user = self.login()?;
        let items: Vec<GhIssue> = self.pages(&format!(
            "{}/issues?state=open&assignee={}",
            self.repo(),
            encode(&user)
        ))?;
        Ok(items
            .iter()
            .filter(|item| item.pull_request.is_none())
            .map(|item| self.with_iteration(Self::issue(item)))
            .collect())
    }

    /// GitHub has no sprints here, so both scopes list the repository's open issues, newest activity first.
    fn board_work_items(&self, _scope: BoardScope) -> Result<Vec<WorkItem>, DevopsError> {
        let user = self.login()?;
        let items: Vec<GhIssue> = self.api(
            &format!(
                "{}/issues?state=open&sort=updated&per_page=100",
                self.repo()
            ),
            "GET",
            None,
        )?;
        Ok(items
            .iter()
            .filter(|item| item.pull_request.is_none())
            .map(|item| {
                let people: Vec<&str> = item
                    .assignees
                    .iter()
                    .map(|person| person.login.as_str())
                    .collect();
                WorkItem {
                    description: String::new(),
                    criteria: String::new(),
                    assigned_to: Some(people.join(", ")),
                    mine: Some(people.contains(&user.as_str())),
                    ..Self::issue(item)
                }
            })
            .collect())
    }

    fn get_work_item(&self, id: u64) -> Result<WorkItem, DevopsError> {
        let item: GhIssue = self.api(&format!("{}/issues/{id}", self.repo()), "GET", None)?;
        Ok(self.with_iteration(Self::issue(&item)))
    }

    fn deployments(&self) -> Result<Vec<Deployment>, DevopsError> {
        let records: Vec<DeployRecord> = self.api(
            &format!("{}/deployments?per_page=30", self.repo()),
            "GET",
            None,
        )?;
        let mut environments: Vec<Deployment> = Vec::new();
        for record in &records {
            let known = environments
                .iter()
                .position(|entry| entry.environment == record.environment);
            if known.is_some_and(|index| environments[index].status == "success") {
                continue;
            }
            let states: Vec<DeployState> = self.api(
                &format!(
                    "{}/deployments/{}/statuses?per_page=1",
                    self.repo(),
                    record.id
                ),
                "GET",
                None,
            )?;
            let state = states.first().map(|entry| entry.state.as_str());
            if state != Some("success") && known.is_some() {
                continue;
            }
            let deployment = Deployment {
                environment: record.environment.clone(),
                branch: if state == Some("success") {
                    record.git_ref.clone()
                } else {
                    String::new()
                },
                status: state.map_or_else(|| "Unknown".to_owned(), |value| value.replace('_', " ")),
            };
            match known {
                Some(index) => environments[index] = deployment,
                None => environments.push(deployment),
            }
        }
        Ok(environments)
    }
}
