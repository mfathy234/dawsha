//! Reads one project's release from its host, and runs one step of a confirmed release, off the window's thread.

use crate::home_pr_load::{PullRequestHttp, TOKEN_FOLDER};
use crate::services::Keystore;
use dawsha_core::local_path::is_local;
use dawsha_devops::directory::DevopsDirectory;
use dawsha_devops::github::GithubProvider;
use dawsha_devops::real::RealCli;
use dawsha_devops::release_github::Page;
use dawsha_devops::remote::DevopsRemote;
use dawsha_devops::tokens::DevopsTokens;
use std::path::Path;

/// Why a project has no releases here: a title and what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub title: &'static str,
    pub words: String,
}

fn unsupported(title: &'static str, words: impl Into<String>) -> Unsupported {
    Unsupported {
        title,
        words: words.into(),
    }
}

#[derive(Clone, Debug)]
pub struct Read {
    pub repo: String,
    pub page: Page,
}

/// Runs `work` with the GitHub client of the project's folder, signed in the way every other read is.
pub fn with_github<T>(
    user_data: &Path,
    folder: &str,
    work: impl FnOnce(&GithubProvider<'_>) -> T,
) -> Result<T, Unsupported> {
    let path = Path::new(folder);
    if !is_local(path) || !path.is_dir() {
        return Err(unsupported(
            "This folder cannot be read",
            "Releases work with a project folder on this computer.",
        ));
    }
    dawsha_git::check_local(path).map_err(|why| unsupported("This folder cannot be read", why))?;
    let keystore = Keystore::open(user_data);
    let tokens = DevopsTokens::new(user_data.join(TOKEN_FOLDER), &keystore);
    let http = PullRequestHttp;
    let directory = DevopsDirectory::new(&RealCli, &http, &tokens, Vec::new(), folder).with_env(
        std::env::var("GH_HOST").ok().as_deref(),
        std::env::var("DAWSHA_GH_COMMAND").ok().as_deref(),
    );
    match directory.detect_folder(folder).map(|found| found.remote) {
        Some(DevopsRemote::Github(remote)) => directory
            .github_provider(&remote, folder)
            .map(|provider| work(&provider))
            .map_err(|error| unsupported("GitHub is not reachable", error.message)),
        Some(DevopsRemote::Azure(_)) => Err(unsupported(
            "No releases for Azure DevOps",
            "Releases work with projects on GitHub.",
        )),
        None => Err(unsupported(
            "No GitHub remote",
            "Releases work once this project has a remote on GitHub.",
        )),
    }
}

pub fn read(user_data: &Path, folder: &str, chosen: Option<u64>) -> Result<Read, Unsupported> {
    with_github(user_data, folder, |github| {
        github
            .release_page(chosen)
            .map(|page| Read {
                repo: github.repo_name(),
                page,
            })
            .map_err(|why| {
                unsupported(
                    "Could not read the releases",
                    format!("{why} Check the sign-in under Settings, Connected accounts."),
                )
            })
    })?
}
