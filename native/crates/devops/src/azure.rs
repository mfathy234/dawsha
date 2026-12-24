//! Azure DevOps provider: pull requests, threads and reviews through the REST API, with az sign-in or a saved token.

use crate::azure_cli::{account_from_token, AzureCredentials};
use crate::azure_review::{count_comments, last_word_is_mine, unread_count};
use crate::azure_types::*;
use crate::model::{
    branch_name, summary_status, AccountState, AccountStatus, BoardScope, Deployment, LineAnchor,
    LineComment, Pipeline, PipelineStatus, ProviderKind, PullRequest, PullRequestDetail,
    ReviewFile, ReviewThread, ReviewVote, Reviewer, ReviewerVote, Via, WorkItem,
};
use crate::provider::{encode_component as encode, unavailable_note, DevopsError, DevopsProvider};
use crate::remote::AzureRemote;
use crate::transport::{CliRunner, HttpReply, HttpRequest, HttpSend};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub(crate) const API_VERSION: &str = "7.1";
pub(crate) const MAX_FILE_BYTES: usize = 500_000;
pub(crate) const MAX_ITEM_RESPONSE_BYTES: usize = MAX_FILE_BYTES + 64 * 1024;
pub(crate) const MAX_DIFF_FILES: usize = 100;
pub(crate) const MERGE_STATUSES: [&str; 4] = ["fixed", "closed", "wontFix", "byDesign"];

/// An Azure DevOps Git repository, read and written through the REST API.
pub struct AzureProvider<'a> {
    pub(crate) remote: AzureRemote,
    pub(crate) runner: &'a dyn CliRunner,
    pub(crate) http: &'a dyn HttpSend,
    pub(crate) token: Option<String>,
    pub(crate) credentials: &'a AzureCredentials,
}

/// The review state of a pull request: its pipelines and threads, with the notices for what could not be read.
pub(crate) struct ReviewStatus {
    pub pipelines: Vec<Pipeline>,
    pub threads: Vec<ReviewThread>,
    pub notices: Vec<String>,
}

impl<'a> AzureProvider<'a> {
    /// A provider for one project. `token` is a saved personal access token; without it az supplies the credential.
    pub fn new(
        remote: AzureRemote,
        runner: &'a dyn CliRunner,
        http: &'a dyn HttpSend,
        token: Option<String>,
        credentials: &'a AzureCredentials,
    ) -> Self {
        Self {
            remote,
            runner,
            http,
            token,
            credentials,
        }
    }

    pub(crate) fn repo_path(&self) -> String {
        format!("git/repositories/{}", encode(&self.remote.repo))
    }

    pub(crate) fn pr_path(&self, id: u64) -> String {
        format!("{}/pullRequests/{id}", self.repo_path())
    }

    fn authorization(&self) -> Result<String, FetchError> {
        match &self.token {
            Some(token) => Ok(format!("Basic {}", STANDARD.encode(format!(":{token}")))),
            None => self
                .credentials
                .get(self.runner)
                .map(|token| format!("Bearer {token}"))
                .map_err(FetchError::Failed),
        }
    }

    fn url(&self, path: &str, scope: Scope, version: &str) -> String {
        let scope_part = match scope {
            Scope::Organization => String::new(),
            Scope::Project => format!("/{}", encode(&self.remote.project)),
        };
        let separator = if path.contains('?') { '&' } else { '?' };
        format!(
            "https://dev.azure.com/{}{scope_part}/_apis/{path}{separator}api-version={version}",
            encode(&self.remote.org)
        )
    }

    /// Sends one request and returns the body text, or None for an empty answer. A limit makes a larger body a TooLarge failure.
    pub(crate) fn send(
        &self,
        path: &str,
        method: &str,
        body: Option<&Value>,
        scope: Scope,
        version: &str,
        limit: Option<usize>,
    ) -> Result<Option<String>, FetchError> {
        let unavailable = || {
            FetchError::Failed(DevopsError::unavailable(
                "Azure DevOps could not complete the request.",
            ))
        };
        for attempt in 0..2 {
            let authorization = self.authorization()?;
            let headers = [
                ("Authorization".to_owned(), authorization),
                ("Accept".to_owned(), "application/json".to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ];
            let request = HttpRequest {
                method: method.to_owned(),
                url: self.url(path, scope, version),
                headers: headers.into_iter().collect(),
                body: body.map(Value::to_string),
            };
            let reply = self.http.send(request).map_err(|_| unavailable())?;
            if matches!(reply.status, 401 | 203) && self.token.is_none() && attempt == 0 {
                self.credentials.invalidate();
                continue;
            }
            return self.interpret(reply, limit);
        }
        Err(unavailable())
    }

    fn interpret(
        &self,
        reply: HttpReply,
        limit: Option<usize>,
    ) -> Result<Option<String>, FetchError> {
        match reply.status {
            203 | 301 | 302 | 401 => Err(FetchError::Failed(DevopsError::new(
                AccountState::SignedOut,
                if self.token.is_some() {
                    "The saved token is invalid or expired."
                } else {
                    "Sign in to Azure DevOps and check again."
                },
            ))),
            403 | 404 => Err(FetchError::Failed(DevopsError::new(
                AccountState::MissingPermission,
                "Azure DevOps denied access to this resource.",
            ))),
            204 => Ok(None),
            status if !(200..300).contains(&status) => Err(FetchError::Failed(
                DevopsError::unavailable("Azure DevOps could not complete the request."),
            )),
            _ => {
                if limit.is_some_and(|max| reply.body.len() > max) {
                    return Err(FetchError::TooLarge);
                }
                Ok(if reply.body.trim().is_empty() {
                    None
                } else {
                    Some(reply.body)
                })
            }
        }
    }

    /// Sends a request and parses the JSON answer as `T`.
    pub(crate) fn fetch<T: DeserializeOwned>(
        &self,
        path: &str,
        method: &str,
        body: Option<&Value>,
        scope: Scope,
        version: &str,
        limit: Option<usize>,
    ) -> Result<T, FetchError> {
        let text = self
            .send(path, method, body, scope, version, limit)?
            .unwrap_or_else(|| "null".to_owned());
        serde_json::from_str(&text).map_err(|_| {
            FetchError::Failed(DevopsError::unavailable(
                "Azure DevOps could not complete the request.",
            ))
        })
    }

    /// A project-scoped call on API version 7.1.
    pub(crate) fn api<T: DeserializeOwned>(
        &self,
        path: &str,
        method: &str,
        body: Option<&Value>,
    ) -> Result<T, DevopsError> {
        self.fetch(path, method, body, Scope::Project, API_VERSION, None)
            .map_err(FetchError::into_devops)
    }

    /// The signed-in identity, read once and kept.
    pub(crate) fn user(&self) -> Result<Identity, DevopsError> {
        let saved = self.token.as_deref();
        if let Some(identity) = self.credentials.identity(&self.remote.org, saved) {
            return Ok(identity);
        }
        let data: ConnectionData = self
            .fetch(
                "connectionData",
                "GET",
                None,
                Scope::Organization,
                "7.1-preview",
                None,
            )
            .map_err(FetchError::into_devops)?;
        self.credentials
            .keep_identity(&self.remote.org, saved, &data.authenticated_user);
        Ok(data.authenticated_user)
    }

    /// The repository's GUID, read once and kept.
    pub(crate) fn repo_id(&self) -> Result<String, DevopsError> {
        let key = format!(
            "{}/{}/{}",
            self.remote.org, self.remote.project, self.remote.repo
        )
        .to_lowercase();
        if let Some(id) = self.credentials.repository(&key) {
            return Ok(id);
        }
        let repo: RepoRef = self.api(&self.repo_path(), "GET", None)?;
        if repo.id.is_empty() {
            return Err(DevopsError::unavailable(
                "The Azure repository ID is unavailable.",
            ));
        }
        self.credentials.keep_repository(key, &repo.id);
        Ok(repo.id)
    }

    /// The account state: a readable identity claim for the CLI path, or the organization's user for a project.
    pub fn status(&self) -> AccountStatus {
        let org = (!self.remote.org.is_empty()).then(|| self.remote.org.clone());
        let mut base = AccountStatus::base(
            ProviderKind::Azure,
            &self.remote.host,
            org,
            AccountState::Unavailable,
        );
        base.has_token = self.token.is_some();
        match self.check_account() {
            Ok((account, via)) => AccountStatus {
                state: AccountState::Connected,
                account,
                via: Some(via),
                ..base
            },
            Err(error) => {
                let mut status = AccountStatus {
                    state: error.state,
                    ..base
                };
                if error.state == AccountState::SignedOut {
                    if self.token.is_some() {
                        status.invalid_token = true;
                    } else {
                        status.command = Some("az login".to_owned());
                    }
                }
                status
            }
        }
    }

    fn check_account(&self) -> Result<(Option<String>, Via), DevopsError> {
        if self.remote.org.is_empty() {
            let token = self.credentials.get(self.runner)?;
            return Ok((account_from_token(&token), Via::Cli));
        }
        let user = self.user()?;
        self.repo_id()?;
        let account = user
            .provider_display_name
            .clone()
            .or(user.display_name.clone());
        Ok((
            account,
            if self.token.is_some() {
                Via::Token
            } else {
                Via::Cli
            },
        ))
    }

    /// Maps one REST pull request into the shared shape, for the signed-in identity `user`.
    pub fn normalize(
        &self,
        pr: &AzurePr,
        user: &Identity,
        pipeline: PipelineStatus,
        new_comments: u64,
        threads: &[ReviewThread],
    ) -> PullRequest {
        let my_name = user
            .display_name
            .clone()
            .or(user.provider_display_name.clone());
        let author = pr
            .created_by
            .display_name
            .clone()
            .or(pr.created_by.provider_display_name.clone())
            .unwrap_or_default();
        let is_author = pr.created_by.id == user.id;
        PullRequest {
            id: pr.pull_request_id,
            title: pr.title.clone(),
            url: format!(
                "https://dev.azure.com/{}/{}/_git/{}/pullrequest/{}",
                encode(&self.remote.org),
                encode(&self.remote.project),
                encode(&self.remote.repo),
                pr.pull_request_id
            ),
            description: pr.description.clone().unwrap_or_default(),
            author,
            is_mine: is_author,
            branch: branch_name(&pr.source_ref_name),
            target: branch_name(&pr.target_ref_name),
            head_sha: pr
                .last_merge_source_commit
                .as_ref()
                .map(|commit| commit.commit_id.clone())
                .unwrap_or_default(),
            pipeline,
            reviewers: pr
                .reviewers
                .iter()
                .map(|reviewer| Reviewer {
                    name: reviewer.display_name.clone().unwrap_or_default(),
                    vote: normalize_vote(reviewer.vote),
                    is_me: reviewer.id == user.id,
                })
                .collect(),
            waiting_on_me: !is_author
                && pr
                    .reviewers
                    .iter()
                    .any(|reviewer| reviewer.id == user.id && reviewer.vote == 0),
            new_comments,
            last_comment_by_me: last_word_is_mine(threads, my_name.as_deref()),
            notices: Vec::new(),
            unread_since_mine: unread_count(threads, my_name.as_deref()),
            work_items: Vec::new(),
        }
    }

    /// Active pull requests matching one search filter, a hundred at a time.
    pub(crate) fn pulls(&self, filter: &str) -> Result<Vec<AzurePr>, DevopsError> {
        let mut results = Vec::new();
        let mut offset = 0;
        loop {
            let batch: Page<AzurePr> = self.api(
                &format!(
                    "{}/pullRequests?searchCriteria.status=active&{filter}&$top=100&$skip={offset}",
                    self.repo_path()
                ),
                "GET",
                None,
            )?;
            let count = batch.value.len();
            results.extend(batch.value);
            if count < 100 {
                return Ok(results);
            }
            offset += 100;
        }
    }

    /// Every active pull request I authored or was asked to review, each with its pipelines, threads and linked items.
    pub fn list_mine(&self) -> Result<Vec<PullRequest>, DevopsError> {
        Ok(self
            .list_open()?
            .into_iter()
            .map(|pull| self.with_details(pull))
            .collect())
    }

    /// The same pull requests as [`Self::list_mine`], from the list calls alone: no pipelines, threads or items yet.
    pub fn list_open(&self) -> Result<Vec<PullRequest>, DevopsError> {
        let user = self.user()?;
        let id = encode(&user.id);
        let authored = self.pulls(&format!("searchCriteria.creatorId={id}"))?;
        let requested = self.pulls(&format!("searchCriteria.reviewerId={id}"))?;
        let mut prs: Vec<AzurePr> = Vec::new();
        for pr in authored.into_iter().chain(requested) {
            match prs
                .iter()
                .position(|known| known.pull_request_id == pr.pull_request_id)
            {
                Some(index) => prs[index] = pr,
                None => prs.push(pr),
            }
        }
        Ok(prs
            .iter()
            .map(|pr| self.normalize(pr, &user, PipelineStatus::Unknown, 0, &[]))
            .collect())
    }

    /// Adds what one listed pull request needs a call each for. A read that fails leaves a notice.
    pub fn with_details(&self, mut pull: PullRequest) -> PullRequest {
        let Ok(user) = self.user() else {
            return pull;
        };
        let my_name = user.display_name.or(user.provider_display_name);
        let review = self.review_status(pull.id);
        let linked = self.linked_work_items(pull.id);
        pull.pipeline = summary_status(&statuses_of(&review.pipelines));
        pull.new_comments = count_comments(&review.threads);
        pull.last_comment_by_me = last_word_is_mine(&review.threads, my_name.as_deref());
        pull.unread_since_mine = unread_count(&review.threads, my_name.as_deref());
        pull.notices = review.notices.into_iter().chain(linked.notices).collect();
        pull.work_items = linked.items;
        pull
    }

    /// The active pull request for a source branch, with its pipeline status.
    pub fn find_branch_pr(&self, branch: &str) -> Result<Option<PullRequest>, DevopsError> {
        let Some(pr) = self
            .pulls(&format!(
                "searchCriteria.sourceRefName={}",
                encode(&format!("refs/heads/{branch}"))
            ))?
            .into_iter()
            .next()
        else {
            return Ok(None);
        };
        let user = self.user()?;
        let (pipelines, notices) = self.pipeline_status(pr.pull_request_id);
        let mut pull = self.normalize(&pr, &user, summary_status(&statuses_of(&pipelines)), 0, &[]);
        pull.notices = notices;
        Ok(Some(pull))
    }

    /// The review threads, pipelines and notices of a pull request. Each part that fails leaves a notice instead of an error.
    pub(crate) fn review_status(&self, id: u64) -> ReviewStatus {
        let (pipelines, mut notices) = self.pipeline_status(id);
        let threads = match self.list_threads(id) {
            Ok(threads) => threads,
            Err(error) => {
                notices.push(unavailable_note(&error, "Review threads", "Code read"));
                Vec::new()
            }
        };
        ReviewStatus {
            pipelines,
            threads,
            notices,
        }
    }
}

/// The vote a reviewer's number means: approve from 5, waiting for the author at -5, changes requested below zero.
pub fn normalize_vote(vote: i64) -> ReviewerVote {
    if vote >= 5 {
        ReviewerVote::Approve
    } else if vote == -5 {
        ReviewerVote::WaitingForAuthor
    } else if vote < 0 {
        ReviewerVote::RequestChanges
    } else {
        ReviewerVote::Waiting
    }
}

pub(crate) fn statuses_of(pipelines: &[Pipeline]) -> Vec<PipelineStatus> {
    pipelines.iter().map(|pipeline| pipeline.status).collect()
}

impl DevopsProvider for AzureProvider<'_> {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Azure
    }

    fn status(&self) -> AccountStatus {
        AzureProvider::status(self)
    }

    fn list_my_pull_requests(&self) -> Result<Vec<PullRequest>, DevopsError> {
        self.list_mine()
    }

    fn list_open_pull_requests(&self) -> Result<Vec<PullRequest>, DevopsError> {
        self.list_open()
    }

    fn add_pull_request_details(&self, pull: PullRequest) -> PullRequest {
        self.with_details(pull)
    }

    fn find_branch(&self, branch: &str) -> Result<Option<PullRequest>, DevopsError> {
        self.find_branch_pr(branch)
    }

    fn get_pull_request(
        &self,
        id: u64,
        include_files: bool,
    ) -> Result<PullRequestDetail, DevopsError> {
        let pr: AzurePr = self.api(&self.pr_path(id), "GET", None)?;
        let user = self.user()?;
        let review = self.review_status(id);
        let comments = count_comments(&review.threads);
        let mut pull = self.normalize(
            &pr,
            &user,
            summary_status(&statuses_of(&review.pipelines)),
            comments,
            &review.threads,
        );
        pull.notices = review.notices;
        let files = if include_files {
            self.files(&pr)?
        } else {
            Vec::<ReviewFile>::new()
        };
        Ok(PullRequestDetail {
            pull,
            files,
            threads: review.threads,
            pipelines: review.pipelines,
        })
    }

    fn list_threads(&self, id: u64) -> Result<Vec<ReviewThread>, DevopsError> {
        let response: Page<AzureThread> =
            self.api(&format!("{}/threads", self.pr_path(id)), "GET", None)?;
        Ok(response.value.iter().filter_map(Self::thread_of).collect())
    }

    fn get_thread(&self, id: u64, thread: &str) -> Result<Option<ReviewThread>, DevopsError> {
        AzureProvider::get_thread(self, id, thread)
    }

    fn reply_to_thread(
        &self,
        id: u64,
        thread: &str,
        text: &str,
        validated: Option<&ReviewThread>,
    ) -> Result<(), DevopsError> {
        self.reply(id, thread, text, validated)
    }

    fn create_thread(
        &self,
        id: u64,
        anchor: Option<&LineAnchor>,
        text: &str,
    ) -> Result<(), DevopsError> {
        self.start_thread(id, anchor, text)
    }

    fn resolve_thread(&self, id: u64, thread: &str) -> Result<(), DevopsError> {
        self.resolve(id, thread)
    }

    fn submit_review(
        &self,
        id: u64,
        vote: ReviewVote,
        text: &str,
        comments: &[LineComment],
        head_sha: Option<&str>,
    ) -> Result<(), DevopsError> {
        self.review(id, vote, text, comments, head_sha)
    }

    fn list_pipelines_for_pr(&self, id: u64) -> Result<Vec<Pipeline>, DevopsError> {
        Ok(self.pipeline_status(id).0)
    }

    fn rerun_pipeline(&self, id: u64, pipeline: &str) -> Result<(), DevopsError> {
        self.rerun(id, pipeline)
    }

    fn my_work_items(&self) -> Result<Vec<WorkItem>, DevopsError> {
        self.assigned_work_items()
    }

    fn board_work_items(&self, scope: BoardScope) -> Result<Vec<WorkItem>, DevopsError> {
        self.board_items(scope)
    }

    fn get_work_item(&self, id: u64) -> Result<WorkItem, DevopsError> {
        self.work_item(id)
    }

    fn deployments(&self) -> Result<Vec<Deployment>, DevopsError> {
        self.environment_deployments()
    }
}
