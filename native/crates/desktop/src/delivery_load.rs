//! The Delivery layout's reads and writes, run off the window's thread: the pull requests and work items the signed-in
//! providers return for the recent folders, the worktree listing and removal of one project, and the merge of a pull request
//! through gh. Every network and git call goes through the devops and workspace crates' real runners.

use crate::delivery_ui::{DeliveryItem, DeliveryPr};
use crate::home_pr_load::{PullRequestHttp, NO_DATA_FOLDER, TOKEN_FOLDER};
use crate::services::{usage_projects, Keystore};
use dawsha_devops::cli::Tools;
use dawsha_devops::directory::{DevopsDirectory, ProjectEntry};
use dawsha_devops::flow::{run_pr_flow, ActionResult, FlowReply, PrRequest};
use dawsha_devops::model::PullRequestDetail;
use dawsha_devops::prflow::MergeMethod;
use dawsha_devops::real::RealCli;
use dawsha_devops::tokens::DevopsTokens;
use dawsha_workspace::{
    list_cleanup, run_cleanup, CleanupItem, CleanupList, CleanupOutcome, CleanupRequest,
    ListOptions,
};
use std::collections::HashMap;
use std::path::Path;

/// What one Delivery read found: the pull requests, the work items, and the first problem a project had.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeliveryLoad {
    pub prs: Vec<DeliveryPr>,
    pub items: Vec<DeliveryItem>,
    pub error: Option<String>,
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
        .get_pull_request(number, false)
        .map_err(|error| error.message)
}
