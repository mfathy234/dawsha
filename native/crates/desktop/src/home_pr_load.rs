//! Home's pull request reads: the open pull requests of the recent projects, read through the DevOps providers the signed-in
//! accounts reach. Runs off the window's thread; a project whose account is not signed in is skipped, so with no account
//! the widget shows its empty state.

use crate::home_pr::PrListed;
use crate::services::{usage_projects, Keystore};
use dawsha_devops::directory::{DevopsDirectory, ProjectEntry};
use dawsha_devops::real::RealCli;
use dawsha_devops::tokens::DevopsTokens;
use dawsha_devops::transport::{HttpReply, HttpRequest, HttpSend};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

/// The folder under the Dawsha data folder where the DevOps tokens are kept.
pub const TOKEN_FOLDER: &str = "devops-tokens";
/// The sentence shown when the Dawsha data folder cannot be found.
pub const NO_DATA_FOLDER: &str = "Could not find the Dawsha data folder.";

/// How long one DevOps request may take before it is given up.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Sends the DevOps providers' requests with ureq; a request that gets no answer is an error the widget shows.
pub struct PullRequestHttp;

impl HttpSend for PullRequestHttp {
    fn send(&self, request: HttpRequest) -> Result<HttpReply, String> {
        static AGENT: LazyLock<ureq::Agent> =
            LazyLock::new(|| ureq::AgentBuilder::new().timeout(REQUEST_TIMEOUT).build());
        let agent = &*AGENT;
        let mut call = agent.request(&request.method, &request.url);
        for (name, value) in &request.headers {
            call = call.set(name, value);
        }
        let result = match &request.body {
            Some(body) => call.send_string(body),
            None => call.call(),
        };
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(_)) => {
                return Err("Could not reach the code host.".to_string())
            }
        };
        let status = response.status();
        let body = response
            .into_string()
            .map_err(|_| "The code host sent an unreadable reply.".to_string())?;
        Ok(HttpReply { status, body })
    }
}

/// What one pull request read found: the open pull requests, and why some projects could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PrLoad {
    pub listed: Vec<PrListed>,
    pub error: Option<String>,
}

/// Reads the open pull requests of the recent folders' projects. Each project's read is independent: one that fails
/// leaves its error behind and the others still show.
pub fn load_pull_requests(user_data: Option<&Path>, folders: &[String]) -> PrLoad {
    let Some(user_data) = user_data else {
        return PrLoad {
            listed: Vec::new(),
            error: Some(NO_DATA_FOLDER.to_string()),
        };
    };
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
    let mut load = PrLoad::default();
    for detected in directory.list() {
        let Some(detection) = detected.detection.as_ref() else {
            continue;
        };
        let project = detected.project.name.clone();
        let provider = match directory.provider(&detection.remote, &detected.project.folder) {
            Ok(provider) => provider,
            Err(error) => {
                load.error
                    .get_or_insert_with(|| format!("{project}: {}", error.message));
                continue;
            }
        };
        match provider.list_my_pull_requests() {
            Ok(prs) => load.listed.extend(prs.into_iter().map(|pr| PrListed {
                project: project.clone(),
                pr,
            })),
            Err(error) => {
                load.error
                    .get_or_insert_with(|| format!("{project}: {}", error.message));
            }
        }
    }
    load
}
