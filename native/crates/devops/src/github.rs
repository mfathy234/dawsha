//! GitHub provider: account status, pull request reads and the GraphQL and REST calls behind them, all through gh.

use crate::cli::{GhCredential, Tools, QUICK_MS, SLOW_MS};
use crate::github_types::*;
use crate::links::closing_issue_numbers;
use crate::model::{
    summary_status, AccountState, AccountStatus, PipelineStatus, ProviderKind, PullRequest,
    PullRequestDetail, ReviewFile, Reviewer, ReviewerVote, Via,
};
use crate::provider::{encode_component as encode, DevopsError, DevopsProvider};
use crate::remote::GithubRemote;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::cell::RefCell;

/// A GitHub repository read and written through gh.
pub struct GithubProvider<'a> {
    pub(crate) remote: GithubRemote,
    pub(crate) cwd: String,
    pub(crate) tools: Tools<'a>,
    pub(crate) token: Option<String>,
    identity: RefCell<Option<String>>,
}

impl<'a> GithubProvider<'a> {
    /// A provider for one repository. `token` is passed to gh through its environment when present.
    pub fn new(remote: GithubRemote, cwd: &str, tools: Tools<'a>, token: Option<String>) -> Self {
        Self {
            remote,
            cwd: cwd.to_owned(),
            tools,
            token,
            identity: RefCell::new(None),
        }
    }

    pub(crate) fn repo(&self) -> String {
        format!(
            "repos/{}/{}",
            encode(&self.remote.owner),
            encode(&self.remote.repo)
        )
    }

    /// Calls the REST API through gh. A JSON body goes to gh on stdin.
    pub(crate) fn api<T: DeserializeOwned>(
        &self,
        path: &str,
        method: &str,
        json: Option<&Value>,
    ) -> Result<T, DevopsError> {
        let mut args = vec![
            "api",
            "--hostname",
            self.remote.host.as_str(),
            "--method",
            method,
            path,
        ];
        let stdin = json.map(Value::to_string);
        if stdin.is_some() {
            args.push("--input");
            args.push("-");
        }
        let credential = self.token.as_deref().map(|token| GhCredential {
            host: &self.remote.host,
            token,
        });
        let timeout = if method == "GET" { QUICK_MS } else { SLOW_MS };
        let reply = self
            .tools
            .gh_with(&self.cwd, &args, timeout, credential, stdin.as_deref());
        if !reply.ok {
            return Err(self.failure(reply.missing, &reply.message));
        }
        let text = if reply.stdout.trim().is_empty() {
            "null"
        } else {
            reply.stdout.trim()
        };
        serde_json::from_str(text)
            .map_err(|_| DevopsError::unavailable("GitHub could not complete the request."))
    }

    /// A GET of something that may not exist: only a 404 is None, any other failure is an error.
    pub(crate) fn api_if_there(&self, path: &str) -> Result<Option<Value>, DevopsError> {
        let args = ["api", "--hostname", self.remote.host.as_str(), path];
        let credential = self.token.as_deref().map(|token| GhCredential {
            host: &self.remote.host,
            token,
        });
        let reply = self
            .tools
            .gh_with(&self.cwd, &args, QUICK_MS, credential, None);
        if !reply.ok {
            if reply.message.to_ascii_lowercase().contains("http 404") {
                return Ok(None);
            }
            return Err(self.failure(reply.missing, &reply.message));
        }
        serde_json::from_str(reply.stdout.trim())
            .map(Some)
            .map_err(|_| DevopsError::unavailable("GitHub could not complete the request."))
    }

    /// Maps a failed gh call to the account state the settings page shows. The message is read, never returned.
    fn failure(&self, missing: bool, message: &str) -> DevopsError {
        if missing {
            return DevopsError::new(
                AccountState::CliMissing,
                "Install the GitHub CLI to connect.",
            );
        }
        let lower = message.to_ascii_lowercase();
        let denied = ["http 403", "http 404", "not accessible", "insufficient"]
            .iter()
            .any(|word| lower.contains(word));
        let signed_out = [
            "http 401",
            "bad credentials",
            "auth login",
            "authentication",
            "gh_token",
        ]
        .iter()
        .any(|word| lower.contains(word));
        if denied {
            DevopsError::new(
                AccountState::MissingPermission,
                "GitHub denied access to this resource.",
            )
        } else if signed_out {
            let text = if self.token.is_some() {
                "The saved token is invalid or expired."
            } else {
                "Sign in to GitHub and check again."
            };
            DevopsError::new(AccountState::SignedOut, text)
        } else {
            DevopsError::unavailable("GitHub could not complete the request.")
        }
    }

    /// Runs a GraphQL query. GraphQL errors of a permission kind become a permission failure.
    pub(crate) fn graph<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: Value,
    ) -> Result<T, DevopsError> {
        let reply: GraphReply<T> = self.api(
            "graphql",
            "POST",
            Some(&json!({ "query": query, "variables": variables })),
        )?;
        if !reply.errors.is_empty() {
            let missing = reply.errors.iter().any(|error| {
                matches!(
                    error.kind.as_deref(),
                    Some("FORBIDDEN" | "NOT_FOUND" | "INSUFFICIENT_SCOPES")
                )
            });
            return Err(if missing {
                DevopsError::new(
                    AccountState::MissingPermission,
                    "GitHub denied access to this resource.",
                )
            } else {
                DevopsError::unavailable("GitHub could not complete the request.")
            });
        }
        reply
            .data
            .ok_or_else(|| DevopsError::unavailable("GitHub could not complete the request."))
    }

    /// Runs a GraphQL query against this repository and returns the `repository` object.
    pub(crate) fn repo_graph<T: DeserializeOwned>(
        &self,
        fields: &str,
        declarations: &str,
        extra: Value,
    ) -> Result<T, DevopsError> {
        let query = format!("query($owner:String!,$repo:String!{declarations}) {{ repository(owner:$owner,name:$repo) {{ {fields} }} }}");
        let mut variables = json!({ "owner": self.remote.owner, "repo": self.remote.repo });
        if let (Some(target), Some(source)) = (variables.as_object_mut(), extra.as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        let data: RepositoryData<T> = self.graph(&query, variables)?;
        Ok(data.repository)
    }

    /// The signed-in login, read once and kept.
    pub(crate) fn login(&self) -> Result<String, DevopsError> {
        if let Some(login) = self.identity.borrow().as_ref() {
            return Ok(login.clone());
        }
        let user: Login = self.api("user", "GET", None)?;
        self.identity.replace(Some(user.login.clone()));
        Ok(user.login)
    }

    /// The account state for this provider: connected with the login, or the reason it is not.
    pub fn status(&self) -> AccountStatus {
        let token = self.token.is_some();
        let mut base = AccountStatus::base(
            ProviderKind::Github,
            &self.remote.host,
            None,
            AccountState::Unavailable,
        );
        base.has_token = token;
        match self.check() {
            Ok(account) => AccountStatus {
                state: AccountState::Connected,
                account: Some(account),
                via: Some(if token { Via::Token } else { Via::Cli }),
                ..base
            },
            Err(error) => {
                let mut status = AccountStatus {
                    state: error.state,
                    ..base
                };
                if error.state == AccountState::SignedOut {
                    if token {
                        status.invalid_token = true;
                    } else {
                        status.command =
                            Some(format!("gh auth login --hostname {}", self.remote.host));
                    }
                }
                status
            }
        }
    }

    fn check(&self) -> Result<String, DevopsError> {
        let account = self.login()?;
        if !self.remote.owner.is_empty() {
            let _: Value = self.api(
                &format!("{}/pulls?state=open&per_page=1", self.repo()),
                "GET",
                None,
            )?;
        }
        Ok(account)
    }

    /// Maps one GraphQL pull request into the shared shape, for the signed-in login `user`.
    pub fn normalize(pr: &GhPr, user: &str) -> PullRequest {
        let mut reviewers: Vec<(String, ReviewerVote)> = Vec::new();
        for review in pr
            .latest_reviews
            .as_ref()
            .map_or(&[][..], |c| c.nodes.as_slice())
        {
            if let Some(author) = &review.author {
                let vote = match review.state.as_str() {
                    "APPROVED" => ReviewerVote::Approve,
                    "CHANGES_REQUESTED" => ReviewerVote::RequestChanges,
                    _ => ReviewerVote::Comment,
                };
                upsert(&mut reviewers, &author.login, vote);
            }
        }
        for request in pr
            .review_requests
            .as_ref()
            .map_or(&[][..], |c| c.nodes.as_slice())
        {
            let name = request
                .requested_reviewer
                .as_ref()
                .and_then(|r| r.login.clone().or_else(|| r.name.clone()));
            if let Some(name) = name {
                upsert(&mut reviewers, &name, ReviewerVote::Waiting);
            }
        }
        let threads = pr
            .review_threads
            .as_ref()
            .map_or(&[][..], |c| c.nodes.as_slice());
        let replies: u64 = threads
            .iter()
            .map(|thread| thread.comments.total_count.unwrap_or(0).saturating_sub(1))
            .sum();
        let reviews = count_u64(
            pr.reviews
                .as_ref()
                .map_or(&[][..], |c| c.nodes.as_slice())
                .iter()
                .filter(|r| r.state != "PENDING" && !r.body.trim().is_empty())
                .count(),
        );
        let mut activities = activities_of(pr, user);
        activities.sort_by(|a, b| a.0.cmp(&b.0));
        let last_mine = activities.iter().fold(
            String::new(),
            |date, (d, mine)| if *mine { d.clone() } else { date },
        );
        let unread = count_u64(
            activities
                .iter()
                .filter(|(date, mine)| !mine && date.as_str() > last_mine.as_str())
                .count(),
        );
        let last_is_mine = activities.last().is_some_and(|(_, mine)| *mine);
        let threads_end_with_me = threads.iter().all(|thread| {
            let comments = &thread.comments.nodes;
            comments.iter().all(|c| author_of(&c.author) != user)
                || comments
                    .last()
                    .is_some_and(|c| author_of(&c.author) == user)
        });
        let mut work_items: Vec<u64> = pr
            .closing_issues_references
            .as_ref()
            .map_or(Vec::new(), |c| c.nodes.iter().map(|i| i.number).collect());
        for number in closing_issue_numbers(pr.body.as_deref().unwrap_or("")) {
            if !work_items.contains(&number) {
                work_items.push(number);
            }
        }
        let pipeline = github_status(
            pr.commits
                .as_ref()
                .and_then(|c| c.nodes.first())
                .and_then(|n| n.commit.status_check_rollup.as_ref())
                .map(|r| r.state.as_str()),
        );
        let waiting_on_me = reviewers
            .iter()
            .any(|(name, vote)| name == user && *vote == ReviewerVote::Waiting);
        let new_comments = pr
            .comments
            .as_ref()
            .and_then(|c| c.total_count)
            .unwrap_or(0)
            + pr.review_threads
                .as_ref()
                .and_then(|c| c.total_count)
                .unwrap_or(0)
            + replies
            + reviews;
        PullRequest {
            id: pr.number,
            title: pr.title.clone(),
            url: pr.url.clone(),
            description: pr.body.clone().unwrap_or_default(),
            author: author_of(&pr.author).to_owned(),
            is_mine: author_of(&pr.author) == user,
            branch: pr.head_ref_name.clone(),
            target: pr.base_ref_name.clone(),
            head_sha: pr.head_ref_oid.clone(),
            pipeline,
            reviewers: reviewers
                .into_iter()
                .map(|(name, vote)| Reviewer {
                    is_me: name == user,
                    name,
                    vote,
                })
                .collect(),
            waiting_on_me,
            new_comments,
            last_comment_by_me: last_is_mine && threads_end_with_me,
            unread_since_mine: unread,
            notices: Vec::new(),
            work_items,
        }
    }

    /// Every open pull request on the repository for one branch, or the ones I authored or review when no branch is given.
    pub(crate) fn pulls(&self, branch: Option<&str>) -> Result<Vec<PullRequest>, DevopsError> {
        let user = self.login()?;
        let mut pulls = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let fields = format!(
                "pullRequests(first:30,after:$cursor,states:OPEN,headRefName:$branch,orderBy:{{field:UPDATED_AT,direction:DESC}}) {{ nodes {{ {PR_FIELDS} }} pageInfo {{ hasNextPage endCursor }} }}"
            );
            let data: PullsData = self.repo_graph(
                &fields,
                ",$cursor:String,$branch:String",
                json!({ "cursor": cursor, "branch": branch }),
            )?;
            for pr in &data.pull_requests.nodes {
                let item = Self::normalize(pr, &user);
                if branch.is_some()
                    || item.is_mine
                    || item.reviewers.iter().any(|reviewer| reviewer.is_me)
                {
                    pulls.push(item);
                }
            }
            cursor = data
                .pull_requests
                .page_info
                .filter(|info| info.has_next_page)
                .and_then(|info| info.end_cursor);
            if cursor.is_none() {
                return Ok(pulls);
            }
        }
    }

    /// Every item of a paged REST list, a hundred at a time.
    pub(crate) fn pages<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, DevopsError> {
        let mut items = Vec::new();
        let separator = if path.contains('?') { '&' } else { '?' };
        let mut page = 1;
        loop {
            let batch: Vec<T> = self.api(
                &format!("{path}{separator}per_page=100&page={page}"),
                "GET",
                None,
            )?;
            let count = batch.len();
            items.extend(batch);
            if count < 100 {
                return Ok(items);
            }
            page += 1;
        }
    }

    /// The pull request with its files, threads and pipelines. A failed pipeline read leaves the list empty.
    pub fn detail(&self, id: u64, include_files: bool) -> Result<PullRequestDetail, DevopsError> {
        let user = self.login()?;
        let files: Vec<FileEntry> = if include_files {
            self.pages(&format!("{}/pulls/{id}/files", self.repo()))?
        } else {
            Vec::new()
        };
        let threads = self.list_threads(id)?;
        let fields = format!("pullRequest(number:$id) {{ {PR_FIELDS} }}");
        let first: PullData = self.repo_graph(&fields, ",$id:Int!", json!({ "id": id }))?;
        let pipelines = self.list_pipelines_for_pr(id).unwrap_or_default();
        let mut pull = Self::normalize(&first.pull_request, &user);
        if pull.pipeline == PipelineStatus::Unknown {
            pull.pipeline = summary_status(&pipelines.iter().map(|p| p.status).collect::<Vec<_>>());
        }
        let files = files
            .into_iter()
            .map(|file| ReviewFile {
                path: file.filename,
                patch: file.patch.unwrap_or_default(),
                too_large: false,
            })
            .collect();
        Ok(PullRequestDetail {
            pull,
            files,
            threads,
            pipelines,
        })
    }
}

/// A count as u64; a count never exceeds it on a real machine.
pub fn count_u64(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn author_of(author: &Option<Login>) -> &str {
    author.as_ref().map_or("", |login| login.login.as_str())
}

fn upsert(list: &mut Vec<(String, ReviewerVote)>, name: &str, vote: ReviewerVote) {
    match list.iter_mut().find(|(existing, _)| existing == name) {
        Some(entry) => entry.1 = vote,
        None => list.push((name.to_owned(), vote)),
    }
}

/// Every comment, thread comment and review with its date, and whether I wrote it.
fn activities_of(pr: &GhPr, user: &str) -> Vec<(String, bool)> {
    let mut activities = Vec::new();
    for comment in pr.comments.as_ref().map_or(&[][..], |c| c.nodes.as_slice()) {
        activities.push((
            comment.created_at.clone(),
            author_of(&comment.author) == user,
        ));
    }
    for thread in pr
        .review_threads
        .as_ref()
        .map_or(&[][..], |c| c.nodes.as_slice())
    {
        for comment in &thread.comments.nodes {
            activities.push((
                comment.created_at.clone(),
                author_of(&comment.author) == user,
            ));
        }
    }
    for review in pr.reviews.as_ref().map_or(&[][..], |c| c.nodes.as_slice()) {
        activities.push((
            review.submitted_at.clone(),
            author_of(&review.author) == user,
        ));
    }
    activities
}
