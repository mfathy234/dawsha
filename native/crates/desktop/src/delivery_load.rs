//! The Delivery layout's reads and writes, run off the window's thread: the pull requests and work items the signed-in
//! providers return for the recent folders, the worktree listing and removal of one project, and the merge of a pull request
//! through gh. Every network and git call goes through the devops and workspace crates' real runners.

use crate::delivery_ui::{DeliveryItem, DeliveryPr};
use crate::home_pr_load::{PullRequestHttp, NO_DATA_FOLDER, TOKEN_FOLDER};
use crate::services::{usage_projects, Keystore};
use dawsha_devops::cli::Tools;
use dawsha_devops::directory::{DevopsDirectory, ProjectEntry};
use dawsha_devops::flow::Overview as PrOverview;
use dawsha_devops::flow::{run_pr_flow, ActionResult, FlowReply, PrRequest};
use dawsha_devops::model::{AccountStatus, BoardScope, PullRequestDetail, ReviewThread, WorkItem};
use dawsha_devops::prflow::MergeMethod;
use dawsha_devops::real::RealCli;
use dawsha_devops::runtime::{apply_action, DevopsAction};
use dawsha_devops::tokens::DevopsTokens;
use dawsha_workspace::{
    delivery_worktree, DeliveryProvider, DeliveryRequest, DeliverySource, PullRequestHead,
    SessionWorktree, WorktreeStore,
};
use dawsha_workspace::{
    list_cleanup, run_cleanup, CleanupItem, CleanupList, CleanupOutcome, CleanupRequest,
    ListOptions,
};
use std::collections::HashMap;
use std::path::Path;

use crate::team_board_ui::{BoardProject, TeamBoardData};

/// What one Delivery read found: the pull requests, the work items, and the first problem a project had.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeliveryLoad {
    pub prs: Vec<DeliveryPr>,
    pub items: Vec<DeliveryItem>,
    pub error: Option<String>,
}

/// A checked account list and detected provider projects for Settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DevopsSnapshot {
    /// Provider account status rows.
    pub accounts: Vec<AccountStatus>,
    /// Projects with their detected provider information.
    pub projects: Vec<dawsha_devops::directory::DevopsProject>,
}

/// Reads connected accounts and projects through the existing provider directory.
pub fn devops_snapshot(
    user_data: Option<&Path>,
    folders: &[String],
) -> Result<DevopsSnapshot, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    let folders = canonical_devops_folders(folders)?;
    Ok(with_directory(user_data, &folders, |directory| {
        DevopsSnapshot {
            accounts: directory.accounts(true),
            projects: directory
                .list()
                .iter()
                .map(|entry| directory.describe(entry))
                .collect(),
        }
    }))
}

/// Checks a token and stores it only through the encrypted token store.
pub fn devops_save_token(
    user_data: Option<&Path>,
    folders: &[String],
    account: &AccountStatus,
    token: &str,
) -> Result<AccountStatus, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    let folders = canonical_devops_folders(folders)?;
    with_directory(user_data, &folders, |directory| {
        directory
            .save_token(
                account.provider,
                &account.host,
                token,
                account.org.as_deref(),
            )
            .map_err(|error| error.message)
    })
}

/// Removes a saved token and returns the resulting account status.
pub fn devops_remove_token(
    user_data: Option<&Path>,
    folders: &[String],
    account: &AccountStatus,
) -> Result<AccountStatus, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    let folders = canonical_devops_folders(folders)?;
    with_directory(user_data, &folders, |directory| {
        directory
            .remove_token(account.provider, &account.host, account.org.as_deref())
            .map_err(|error| error.message)
    })
}

/// Resolves saved project roots before Git reads them and returns plain, launch-safe paths.
pub fn canonical_devops_folders(folders: &[String]) -> Result<Vec<String>, String> {
    folders
        .iter()
        .map(|folder| {
            let canonical = std::fs::canonicalize(folder)
                .map_err(|_| "A saved project folder could not be found or opened.".to_string())?;
            if !canonical.is_dir() {
                return Err("A saved project folder is not a directory.".to_string());
            }
            let shown = canonical.to_string_lossy();
            Ok(shown.strip_prefix("\\\\?\\").unwrap_or(&shown).to_string())
        })
        .collect()
}

/// Runs a read against the DevOps directory of the recent folders. The keystore, tokens and sender live for the call only.
fn with_directory<T>(
    user_data: &Path,
    folders: &[String],
    read: impl FnOnce(&DevopsDirectory<'_, Keystore>) -> T,
) -> T {
    let keystore = Keystore::open(user_data);
    let tokens = DevopsTokens::new(user_data.join(TOKEN_FOLDER), &keystore);
    let http = PullRequestHttp;
    let cwd = folders.first().cloned().unwrap_or_default();
    let projects: Vec<ProjectEntry> = usage_projects(folders)
        .into_iter()
        .map(|project| ProjectEntry {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect();
    let directory = DevopsDirectory::new(&RealCli, &http, &tokens, projects, &cwd).with_env(
        std::env::var("GH_HOST").ok().as_deref(),
        std::env::var("DAWSHA_GH_COMMAND").ok().as_deref(),
    );
    read(&directory)
}

fn note(load: &mut DeliveryLoad, project: &str, message: &str) {
    load.error
        .get_or_insert_with(|| format!("{project}: {message}"));
}

/// Reads every project's open pull requests and assigned work items. A project whose read fails leaves its problem
/// behind and the others still show.
pub fn load_delivery(user_data: Option<&Path>, folders: &[String]) -> DeliveryLoad {
    let Some(user_data) = user_data else {
        return DeliveryLoad {
            error: Some(NO_DATA_FOLDER.to_string()),
            ..DeliveryLoad::default()
        };
    };
    with_directory(user_data, folders, read_projects)
}

/// Reads the Team Board's PRs, sprint/open work items and deployments through the existing providers.
pub fn load_team_board(
    user_data: Option<&Path>,
    folders: &[String],
    scope: BoardScope,
) -> Result<TeamBoardData, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    let folders = canonical_devops_folders(folders)?;
    Ok(with_directory(user_data, &folders, |directory| {
        let mut data = TeamBoardData::default();
        for detected in directory.list() {
            let Some(detection) = detected.detection.as_ref() else {
                continue;
            };
            let project = &detected.project;
            let provider_kind = directory.describe(&detected).provider;
            let Some(provider_kind) = provider_kind else {
                continue;
            };
            let provider = match directory.provider(&detection.remote, &project.folder) {
                Ok(provider) => provider,
                Err(error) => {
                    data.projects.push(BoardProject {
                        id: project.id.clone(),
                        name: project.name.clone(),
                        folder: project.folder.clone(),
                        provider: provider_kind,
                        error: Some(error.message),
                        prs: Vec::new(),
                        items: Vec::new(),
                        deployments: Vec::new(),
                    });
                    continue;
                }
            };
            let mut row = BoardProject {
                id: project.id.clone(),
                name: project.name.clone(),
                folder: project.folder.clone(),
                provider: provider_kind,
                prs: Vec::new(),
                items: Vec::new(),
                deployments: Vec::new(),
                error: None,
            };
            match provider.list_my_pull_requests() {
                Ok(prs) => row.prs = prs,
                Err(error) => row.error = Some(error.message),
            }
            match provider.board_work_items(scope) {
                Ok(items) => row.items = items,
                Err(error) => append_note(&mut row.error, &error.message),
            }
            match provider.deployments() {
                Ok(deployments) => row.deployments = deployments,
                Err(error) => append_note(&mut row.error, &error.message),
            }
            data.projects.push(row);
        }
        data
    }))
}

/// Reads one work item's full description and criteria from its owning provider project.
pub fn load_work_item(
    user_data: Option<&Path>,
    folders: &[String],
    project_id: &str,
    id: u64,
) -> Result<WorkItem, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    let folders = canonical_devops_folders(folders)?;
    with_directory(user_data, &folders, |directory| {
        let detected = directory
            .project(project_id)
            .ok_or_else(|| "That project is no longer available.".to_string())?;
        let detection = detected
            .detection
            .as_ref()
            .ok_or_else(|| "That project has no connected provider.".to_string())?;
        let provider = directory
            .provider(&detection.remote, &detected.project.folder)
            .map_err(|error| error.message)?;
        provider.get_work_item(id).map_err(|error| error.message)
    })
}

fn append_note(note: &mut Option<String>, next: &str) {
    match note {
        Some(current) => {
            current.push(' ');
            current.push_str(next);
        }
        None => *note = Some(next.to_string()),
    }
}

fn read_projects(directory: &DevopsDirectory<'_, Keystore>) -> DeliveryLoad {
    let mut load = DeliveryLoad::default();
    for detected in directory.list() {
        let Some(detection) = detected.detection.as_ref() else {
            continue;
        };
        let project = detected.project.name.clone();
        let folder = detected.project.folder.clone();
        let kind = directory.describe(&detected).provider;
        let provider = match directory.provider(&detection.remote, &folder) {
            Ok(provider) => provider,
            Err(error) => {
                note(&mut load, &project, &error.message);
                continue;
            }
        };
        match provider.list_my_pull_requests() {
            Ok(prs) => load.prs.extend(prs.into_iter().map(|pr| DeliveryPr {
                folder: folder.clone(),
                project: project.clone(),
                provider: kind,
                pr,
            })),
            Err(error) => note(&mut load, &project, &error.message),
        }
        match provider.my_work_items() {
            Ok(items) => load
                .items
                .extend(items.into_iter().map(|item| DeliveryItem {
                    project: project.clone(),
                    folder: folder.clone(),
                    provider: kind,
                    item,
                })),
            Err(error) => note(&mut load, &project, &error.message),
        }
    }
    load
}

/// The worktrees of a project with what git says about each. `refresh` fetches first, because the user asked for it.
pub fn list_worktrees(
    folder: &str,
    open_paths: &[String],
    refresh: bool,
) -> Result<CleanupList, String> {
    list_cleanup(
        folder,
        open_paths,
        &ListOptions {
            refresh,
            merged_heads: HashMap::new(),
        },
    )
}

/// Removes the chosen worktrees through the workspace crate's safe removal.
pub fn remove_worktrees(
    folder: &str,
    open_paths: &[String],
    items: Vec<CleanupItem>,
) -> Result<CleanupOutcome, String> {
    run_cleanup(&CleanupRequest {
        repo: folder.to_string(),
        open_paths: open_paths.to_vec(),
        items,
        merged_heads: HashMap::new(),
    })
}

/// Safely removes a clean worktree after a watched pull request ends; returns false for a regular checkout.
pub fn tidy_pr_worktree(
    folder: &str,
    open_paths: &[String],
    branch: &str,
    head_sha: &str,
    merged: bool,
) -> Result<bool, String> {
    let canonical = std::fs::canonicalize(folder)
        .map_err(|_| "The session folder could not be found or opened.".to_string())?;
    if !canonical.is_dir() {
        return Err("The session folder is not a directory.".to_string());
    }
    let plain = canonical.to_string_lossy();
    let plain = plain.strip_prefix("\\\\?\\").unwrap_or(&plain);
    let mut options = ListOptions::default();
    if merged && !branch.is_empty() && !head_sha.is_empty() {
        options
            .merged_heads
            .insert(branch.to_string(), head_sha.to_string());
    }
    let listing = list_cleanup(plain, open_paths, &options)?;
    let candidate = listing.candidates.iter().find(|candidate| {
        std::fs::canonicalize(&candidate.path)
            .ok()
            .is_some_and(|path| path == canonical)
    });
    let Some(candidate) = candidate else {
        return Ok(false);
    };
    if candidate.in_use || dawsha_workspace::is_risky(candidate) {
        return Err("The worktree has changes or is still in use, so it was kept.".to_string());
    }
    let outcome = dawsha_workspace::run_cleanup(&CleanupRequest {
        repo: plain.to_string(),
        open_paths: open_paths.to_vec(),
        items: vec![CleanupItem {
            path: candidate.path.clone(),
            branch: candidate.branch.clone(),
            force: false,
            delete_branch: false,
        }],
        merged_heads: options.merged_heads,
    })?;
    if !outcome.failed.is_empty() || !outcome.removed.contains(&candidate.path) {
        return Err(outcome
            .failed
            .first()
            .map(|failure| failure.error.clone())
            .unwrap_or_else(|| "The worktree could not be removed and was kept.".to_string()));
    }
    Ok(true)
}

/// Merges one pull request with gh, squashing, on the commit the user saw. Returns gh's message on success.
pub fn merge_pull_request(folder: &str, number: u64, head_sha: &str) -> Result<String, String> {
    let gh_override = std::env::var("DAWSHA_GH_COMMAND").ok();
    let tools = Tools::new(&RealCli, gh_override.as_deref());
    let request = PrRequest::Merge {
        folder: folder.to_string(),
        number,
        head_sha: head_sha.to_string(),
        method: MergeMethod::Squash,
    };
    match run_pr_flow(&tools, &request) {
        FlowReply::Action(ActionResult::Done { message, .. }) => Ok(message),
        FlowReply::Action(ActionResult::Refused { error }) => Err(error),
        FlowReply::Overview(_) => Err("Dawsha could not merge the pull request.".to_string()),
    }
}

/// Reads the current branch's pull request overview through the existing gh flow.
pub fn pull_request_overview(folder: &str) -> PrOverview {
    let gh_override = std::env::var("DAWSHA_GH_COMMAND").ok();
    let tools = Tools::new(&RealCli, gh_override.as_deref());
    match run_pr_flow(
        &tools,
        &PrRequest::Overview {
            folder: folder.to_string(),
        },
    ) {
        FlowReply::Overview(overview) => *overview,
        FlowReply::Action(_) => PrOverview::Failed {
            message: "Dawsha could not read the pull request overview.".to_string(),
        },
    }
}

/// Creates a pull request for the current branch through the existing validation and gh flow.
pub fn create_pull_request(
    folder: &str,
    title: &str,
    body: &str,
    base: &str,
    draft: bool,
) -> ActionResult {
    let gh_override = std::env::var("DAWSHA_GH_COMMAND").ok();
    let tools = Tools::new(&RealCli, gh_override.as_deref());
    match run_pr_flow(
        &tools,
        &PrRequest::Create {
            folder: folder.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            base: base.to_string(),
            draft,
        },
    ) {
        FlowReply::Action(action) => action,
        FlowReply::Overview(_) => ActionResult::Refused {
            error: "Dawsha could not create the pull request.".to_string(),
        },
    }
}

/// The Git remote name detected for a project, used when fetching a PR head into a session worktree.
pub fn devops_remote_name(
    user_data: Option<&Path>,
    folders: &[String],
    folder: &str,
) -> Result<String, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    with_directory(user_data, folders, |directory| {
        directory
            .list()
            .into_iter()
            .find(|detected| detected.project.folder == folder)
            .and_then(|detected| detected.detection.map(|detection| detection.remote_name))
            .ok_or_else(|| {
                "This project has no supported Git remote for pull requests.".to_string()
            })
    })
}

/// Creates a PR-head worktree using the provider's detected remote and the workspace safety checks.
pub fn pull_request_worktree(
    store: &mut WorktreeStore,
    folder: &str,
    remote: &str,
    github: bool,
    pull: PullRequestHead,
    short: &str,
) -> Result<SessionWorktree, String> {
    let id = pull.id;
    let provider = PullHeadProvider { github, pull };
    let request = DeliveryRequest {
        folder: folder.to_string(),
        remote: remote.to_string(),
        short: short.to_string(),
        source: DeliverySource::PullRequest(id),
    };
    delivery_worktree(store, &provider, &request, std::time::Instant::now())
}

struct PullHeadProvider {
    github: bool,
    pull: PullRequestHead,
}

impl DeliveryProvider for PullHeadProvider {
    fn is_github(&self) -> bool {
        self.github
    }

    fn pull_request(&self, id: u64) -> Result<PullRequestHead, String> {
        if id == self.pull.id {
            Ok(self.pull.clone())
        } else {
            Err(format!(
                "Pull request #{id} is not the one this session starts from."
            ))
        }
    }

    fn work_item(&self, id: u64) -> Result<dawsha_workspace::WorkItemTitle, String> {
        Err(format!(
            "Work item #{id} is not started from this pull request."
        ))
    }
}

/// Reads one pull request with its threads and pipelines from the provider of its folder.
pub fn load_pull_request(
    user_data: Option<&Path>,
    folders: &[String],
    folder: &str,
    number: u64,
) -> Result<PullRequestDetail, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    with_directory(user_data, folders, |directory| {
        read_pull_request(directory, folder, number)
    })
}

fn read_pull_request(
    directory: &DevopsDirectory<'_, Keystore>,
    folder: &str,
    number: u64,
) -> Result<PullRequestDetail, String> {
    let detected = directory
        .list()
        .into_iter()
        .find(|detected| detected.project.folder == folder)
        .ok_or_else(|| "This folder is not a project Dawsha knows.".to_string())?;
    let detection = detected
        .detection
        .as_ref()
        .ok_or_else(|| "This project has no pull request host to read from.".to_string())?;
    let provider = directory
        .provider(&detection.remote, folder)
        .map_err(|error| error.message)?;
    provider
        .get_pull_request(number, true)
        .map_err(|error| error.message)
}

/// Reads only the review threads for one pull request, leaving files and pipeline data to the existing detail view.
pub fn load_review_threads(
    user_data: Option<&Path>,
    folders: &[String],
    folder: &str,
    number: u64,
) -> Result<Vec<ReviewThread>, String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    with_directory(user_data, folders, |directory| {
        let detected = directory
            .list()
            .into_iter()
            .find(|detected| detected.project.folder == folder)
            .ok_or_else(|| "This folder is not a project Dawsha knows.".to_string())?;
        let detection = detected
            .detection
            .as_ref()
            .ok_or_else(|| "This project has no pull request host to read from.".to_string())?;
        let provider = directory
            .provider(&detection.remote, folder)
            .map_err(|error| error.message)?;
        provider.list_threads(number).map_err(|error| error.message)
    })
}

/// Applies a validated review action through the provider for the pull request's project.
pub fn act_on_pull_request(
    user_data: Option<&Path>,
    folders: &[String],
    folder: &str,
    number: u64,
    action: &DevopsAction,
) -> Result<(), String> {
    let Some(user_data) = user_data else {
        return Err(NO_DATA_FOLDER.to_string());
    };
    with_directory(user_data, folders, |directory| {
        let detected = directory
            .list()
            .into_iter()
            .find(|detected| detected.project.folder == folder)
            .ok_or_else(|| "This folder is not a project Dawsha knows.".to_string())?;
        let detection = detected
            .detection
            .as_ref()
            .ok_or_else(|| "This project has no pull request host to act on.".to_string())?;
        let provider = directory
            .provider(&detection.remote, folder)
            .map_err(|error| error.message)?;
        apply_action(provider.as_ref(), number, action).map_err(|error| error.message)
    })
}
