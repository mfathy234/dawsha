//! The Board's reads, one source and one part at a time, so each is shown when it arrives. All of it runs off the
//! window's thread.

use crate::delivery_load::{canonical_devops_folders, with_directory};
use crate::home_pr_load::NO_DATA_FOLDER;
use dawsha_devops::model::{BoardScope, ProviderKind, PullRequest, WorkItem};
use dawsha_devops::provider::{DevopsError, DevopsProvider};
use dawsha_devops::remote::DevopsRemote;
use std::path::Path;

/// How many reads run at the same time.
pub const AT_ONCE: usize = 4;

/// One repository the Board reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The project's id, which is its folder.
    pub id: String,
    pub name: String,
    pub folder: String,
    pub kind: ProviderKind,
    pub remote: DevopsRemote,
    /// Sources with the same value list the same stories and tasks, so they are read once.
    pub group: String,
}

/// What there is to read, found from the folders alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardPlan {
    pub sources: Vec<Source>,
    /// Folders that were left out of the read.
    pub note: Option<String>,
}

/// One answer for the Board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardRead {
    /// A source's open pull requests, without what each needs its own calls for.
    Pulls {
        id: String,
        result: Result<Vec<PullRequest>, String>,
    },
    /// The stories and tasks of one group of sources.
    Items {
        group: String,
        scope: BoardScope,
        result: Result<Vec<WorkItem>, String>,
    },
    /// One pull request with its pipelines, threads and linked items.
    Detail { id: String, pull: Box<PullRequest> },
}

/// Runs `run` on every item, at most [`AT_ONCE`] together, and keeps their order.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut results = Vec::with_capacity(items.len());
    for chunk in items.chunks(AT_ONCE) {
        std::thread::scope(|scope| {
            let running: Vec<_> = chunk.iter().map(|item| scope.spawn(|| run(item))).collect();
            for handle in running {
                match handle.join() {
                    Ok(result) => results.push(result),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
        });
    }
    results
}

fn detect(user_data: &Path, folder: &String) -> Option<Source> {
    with_directory(user_data, std::slice::from_ref(folder), |directory| {
        let detected = directory.list().into_iter().next()?;
        let kind = directory.describe(&detected).provider?;
        let remote = detected.detection?.remote;
        let project = detected.project;
        let group = match &remote {
            DevopsRemote::Azure(azure) => {
                format!("{}/{}/{}", azure.host, azure.org, azure.project).to_lowercase()
            }
            DevopsRemote::Github(_) => project.id.clone(),
        };
        Some(Source {
            id: project.id,
            name: project.name,
            folder: project.folder,
            kind,
            remote,
            group,
        })
    })
}

/// The repositories behind the folders. Folders of one repository are one source, preferring a shown one.
pub fn find_sources(user_data: &Path, folders: &[String], hidden: &[String]) -> Vec<Source> {
    let found: Vec<Source> = in_parallel(folders, |folder| detect(user_data, folder))
        .into_iter()
        .flatten()
        .collect();
    let mut sources: Vec<Source> = Vec::new();
    for source in found {
        match sources
            .iter_mut()
            .find(|known| known.remote == source.remote)
        {
            Some(known) if hidden.contains(&known.id) && !hidden.contains(&source.id) => {
                *known = source
            }
            Some(_) => {}
            None => sources.push(source),
        }
    }
    sources
}

/// Finds what the Board reads. `force` also asks az for a new sign-in.
pub fn plan_board(
    user_data: Option<&Path>,
    folders: &[String],
    hidden: &[String],
    force: bool,
) -> Result<BoardPlan, String> {
    let user_data = user_data.ok_or_else(|| NO_DATA_FOLDER.to_string())?;
    if force {
        crate::delivery_load::forget_sign_in();
    }
    let folders = canonical_devops_folders(folders);
    Ok(BoardPlan {
        sources: find_sources(user_data, &folders.found, hidden),
        note: folders.note(),
    })
}

/// Runs one read against a source's provider.
pub fn with_provider<T>(
    user_data: &Path,
    source: &Source,
    read: impl FnOnce(&dyn DevopsProvider) -> Result<T, DevopsError>,
) -> Result<T, String> {
    with_directory(
        user_data,
        std::slice::from_ref(&source.folder),
        |directory| {
            directory
                .provider(&source.remote, &source.folder)
                .and_then(|provider| read(provider.as_ref()))
                .map_err(|error| error.message)
        },
    )
}

pub fn load_pulls(user_data: &Path, source: &Source) -> Result<Vec<PullRequest>, String> {
    with_provider(user_data, source, |provider| {
        provider.list_open_pull_requests()
    })
}

pub fn load_items(
    user_data: &Path,
    source: &Source,
    scope: BoardScope,
) -> Result<Vec<WorkItem>, String> {
    with_provider(user_data, source, |provider| {
        provider.board_work_items(scope)
    })
}

/// The work items assigned to the signed-in account.
pub fn load_my_items(user_data: &Path, source: &Source) -> Result<Vec<WorkItem>, String> {
    with_provider(user_data, source, |provider| provider.my_work_items())
}

/// The pull request with its details; as it was when the source cannot be reached at all.
pub fn load_details(user_data: &Path, source: &Source, pull: PullRequest) -> PullRequest {
    let kept = pull.clone();
    with_provider(user_data, source, |provider| {
        Ok(provider.add_pull_request_details(pull))
    })
    .unwrap_or(kept)
}
