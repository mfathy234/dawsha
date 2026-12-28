//! Finds the DevOps remote of each project folder, the accounts behind those remotes, and a provider for each account.

use crate::azure::AzureProvider;
use crate::azure_cli::AzureCredentials;
use crate::cli::{GhCredential, Tools, QUICK_MS};
use crate::github::GithubProvider;
use crate::model::{AccountState, AccountStatus, ProviderKind};
use crate::provider::{DevopsError, DevopsProvider};
use crate::remote::{parse_remote, AzureRemote, DevopsRemote, GithubRemote};
use crate::tokens::DevopsTokens;
use crate::transport::{CliRunner, HttpSend};
use dawsha_accounts::cipher::Cipher;
use serde_json::Value;

/// A project the user added: its id, name and folder on disk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectEntry {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// The remote a folder uses, the name git gives it, and whether several GitHub remotes make it ambiguous.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Detection {
    pub remote: DevopsRemote,
    pub remote_name: String,
    pub multiple_github_remotes: bool,
}

/// A project with what was found in its folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Detected {
    pub project: ProjectEntry,
    pub detection: Option<Detection>,
}

/// A project as the window lists it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DevopsProject {
    pub id: String,
    pub name: String,
    pub provider: Option<ProviderKind>,
    pub host: Option<String>,
    pub org: Option<String>,
}

#[derive(Clone, Debug)]
struct Target {
    remote: DevopsRemote,
    cwd: String,
}

/// The directory of DevOps accounts for a set of projects, reading remotes through git and gh and tokens through the store.
pub struct DevopsDirectory<'a, C: Cipher> {
    runner: &'a dyn CliRunner,
    http: &'a dyn HttpSend,
    tokens: &'a DevopsTokens<'a, C>,
    projects: Vec<ProjectEntry>,
    cwd: String,
    gh_override: Option<String>,
    gh_host: Option<String>,
    azure: AzureCredentials,
}

fn host_is_safe(host: &str) -> bool {
    host.len() <= 253
        && !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
        && host
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && host
            .bytes()
            .last()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
}

/// The host a remote's token and account are kept under.
pub fn remote_host(remote: &DevopsRemote) -> &str {
    match remote {
        DevopsRemote::Github(github) => &github.host,
        DevopsRemote::Azure(azure) => &azure.host,
    }
}

/// The key a saved token is stored under: the host, plus the organization for Azure.
pub fn token_host(remote: &DevopsRemote) -> String {
    match remote {
        DevopsRemote::Azure(azure) if !azure.org.is_empty() => {
            format!("{}/{}", azure.host, azure.org.to_lowercase())
        }
        _ => remote_host(remote).to_owned(),
    }
}

fn kind_of(remote: &DevopsRemote) -> ProviderKind {
    match remote {
        DevopsRemote::Github(_) => ProviderKind::Github,
        DevopsRemote::Azure(_) => ProviderKind::Azure,
    }
}

fn default_github(cwd: &str) -> Target {
    Target {
        remote: DevopsRemote::Github(GithubRemote {
            host: "github.com".into(),
            owner: String::new(),
            repo: String::new(),
        }),
        cwd: cwd.to_owned(),
    }
}

fn default_azure(cwd: &str) -> Target {
    Target {
        remote: DevopsRemote::Azure(AzureRemote {
            host: "dev.azure.com".into(),
            org: String::new(),
            project: String::new(),
            repo: String::new(),
        }),
        cwd: cwd.to_owned(),
    }
}

/// Whether a URL names GitLab or Bitbucket, which never need a GitHub check.
fn is_other_host(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["gitlab.com", "bitbucket.org"].iter().any(|host| {
        lower.match_indices(host).any(|(start, _)| {
            let before_ok = lower[..start]
                .chars()
                .last()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            let after_ok = lower[start + host.len()..]
                .chars()
                .next()
                .is_none_or(|c| c == ':' || c == '/');
            before_ok && after_ok
        })
    })
}

impl<'a, C: Cipher> DevopsDirectory<'a, C> {
    /// A directory over the projects, with the runner, HTTP sender and token store it uses. `cwd` is the folder for account checks without a project.
    pub fn new(
        runner: &'a dyn CliRunner,
        http: &'a dyn HttpSend,
        tokens: &'a DevopsTokens<'a, C>,
        projects: Vec<ProjectEntry>,
        cwd: &str,
    ) -> Self {
        Self {
            runner,
            http,
            tokens,
            projects,
            cwd: cwd.to_owned(),
            gh_override: None,
            gh_host: None,
            azure: AzureCredentials::new(),
        }
    }

    /// Uses a sign-in cache that outlives this directory.
    pub fn with_azure(mut self, azure: AzureCredentials) -> Self {
        self.azure = azure;
        self
    }

    /// Applies the environment overrides: GH_HOST adds a GitHub Enterprise host, DAWSHA_GH_COMMAND names another gh program.
    pub fn with_env(mut self, gh_host: Option<&str>, gh_override: Option<&str>) -> Self {
        self.gh_host = gh_host
            .map(str::to_ascii_lowercase)
            .filter(|host| host_is_safe(host));
        self.gh_override = gh_override.map(str::to_owned);
        self
    }

    fn tools(&self) -> Tools<'a> {
        Tools::new(self.runner, self.gh_override.as_deref())
    }

    fn explicit_hosts(&self) -> Vec<String> {
        self.gh_host.iter().cloned().collect()
    }

    /// The GitHub Enterprise hosts gh knows about, plus the one from GH_HOST.
    fn enterprise_hosts(&self) -> Vec<String> {
        let reply = self
            .tools()
            .gh(&self.cwd, &["auth", "status", "--json", "hosts"], QUICK_MS);
        let mut hosts = self.explicit_hosts();
        if let Ok(Value::Object(value)) = serde_json::from_str::<Value>(&reply.stdout) {
            if let Some(Value::Object(known)) = value.get("hosts") {
                hosts.extend(known.keys().filter(|host| host_is_safe(host)).cloned());
            }
        }
        hosts
    }

    /// The remote a project folder uses. origin is preferred; GitHub Enterprise hosts are checked only when needed.
    pub fn detect_folder(&self, folder: &str) -> Option<Detection> {
        let reply = self.tools().git(folder, &["remote", "-v"], QUICK_MS);
        if !reply.ok {
            return None;
        }
        let mut remotes: Vec<(String, String)> = reply
            .stdout
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split_whitespace().collect();
                (parts.len() == 3 && parts[2] == "(fetch)")
                    .then(|| (parts[0].to_owned(), parts[1].to_owned()))
            })
            .collect();
        remotes.sort_by_key(|(name, _)| name.as_str() != "origin");
        let hosts = self.explicit_hosts();
        let mut parsed: Vec<(String, String, Option<DevopsRemote>)> = remotes
            .into_iter()
            .map(|(name, url)| {
                let remote = parse_remote(&url, &hosts);
                (name, url, remote)
            })
            .collect();
        if parsed
            .iter()
            .any(|(_, url, remote)| remote.is_none() && !is_other_host(url))
        {
            let enterprise = self.enterprise_hosts();
            for entry in parsed.iter_mut().filter(|entry| entry.2.is_none()) {
                entry.2 = parse_remote(&entry.1, &enterprise);
            }
        }
        let github_count = parsed
            .iter()
            .filter(|(_, _, remote)| matches!(remote, Some(DevopsRemote::Github(_))))
            .count();
        let (name, _, remote) = parsed.into_iter().find(|(_, _, remote)| remote.is_some())?;
        Some(Detection {
            remote: remote?,
            remote_name: name,
            multiple_github_remotes: github_count > 1,
        })
    }

    /// Whether the GitHub CLI's default repository should be used: always for several GitHub remotes, else unless the repository is a fork.
    pub fn uses_github_default(
        &self,
        folder: &str,
        detection: &Detection,
        repo: &str,
        token: Option<&str>,
    ) -> bool {
        if detection.multiple_github_remotes {
            return true;
        }
        let host = remote_host(&detection.remote).to_owned();
        let credential = token.map(|token| GhCredential { host: &host, token });
        let reply = self.tools().gh_with(
            folder,
            &["repo", "view", repo, "--json", "isFork"],
            QUICK_MS,
            credential,
            None,
        );
        if !reply.ok {
            return true;
        }
        serde_json::from_str::<Value>(&reply.stdout)
            .ok()
            .and_then(|value| value.get("isFork").and_then(Value::as_bool))
            != Some(false)
    }

    /// Every project with what was found in its folder.
    pub fn list(&self) -> Vec<Detected> {
        self.projects
            .iter()
            .map(|project| Detected {
                detection: self.detect_folder(&project.folder),
                project: project.clone(),
            })
            .collect()
    }

    /// One project with what was found in its folder, or None when the id is unknown.
    pub fn project(&self, id: &str) -> Option<Detected> {
        let project = self.projects.iter().find(|project| project.id == id)?;
        Some(Detected {
            detection: self.detect_folder(&project.folder),
            project: project.clone(),
        })
    }

    /// The project as the window shows it.
    pub fn describe(&self, detected: &Detected) -> DevopsProject {
        let remote = detected
            .detection
            .as_ref()
            .map(|detection| &detection.remote);
        DevopsProject {
            id: detected.project.id.clone(),
            name: detected.project.name.clone(),
            provider: remote.map(kind_of),
            host: remote.map(|remote| remote_host(remote).to_owned()),
            org: match remote {
                Some(DevopsRemote::Azure(azure)) => Some(azure.org.clone()),
                _ => None,
            },
        }
    }

    /// A provider for a remote, with the saved token for that account when there is one.
    pub fn provider(
        &self,
        remote: &DevopsRemote,
        cwd: &str,
    ) -> Result<Box<dyn DevopsProvider + '_>, DevopsError> {
        let token = match remote {
            DevopsRemote::Azure(azure) if azure.org.is_empty() => None,
            _ => self.saved_token(remote)?,
        };
        Ok(self.provider_with(remote, cwd, token))
    }

    /// The GitHub provider itself, with the saved token for that account when there is one.
    pub fn github_provider(
        &self,
        remote: &GithubRemote,
        cwd: &str,
    ) -> Result<GithubProvider<'a>, DevopsError> {
        let token = self.saved_token(&DevopsRemote::Github(remote.clone()))?;
        Ok(GithubProvider::new(
            remote.clone(),
            cwd,
            self.tools(),
            token,
        ))
    }

    fn provider_with(
        &self,
        remote: &DevopsRemote,
        cwd: &str,
        token: Option<String>,
    ) -> Box<dyn DevopsProvider + '_> {
        match remote {
            DevopsRemote::Github(github) => Box::new(GithubProvider::new(
                github.clone(),
                cwd,
                self.tools(),
                token,
            )),
            DevopsRemote::Azure(azure) => Box::new(AzureProvider::new(
                azure.clone(),
                self.runner,
                self.http,
                token,
                &self.azure,
            )),
        }
    }

    fn saved_token(&self, remote: &DevopsRemote) -> Result<Option<String>, DevopsError> {
        self.tokens
            .get(kind_of(remote).as_str(), &token_host(remote))
            .map_err(DevopsError::unavailable)
    }

    /// The GitHub token saved for a host, if any.
    pub fn github_token(&self, host: &str) -> Result<Option<String>, DevopsError> {
        self.tokens
            .get("github", host)
            .map_err(DevopsError::unavailable)
    }

    /// Every account the directory knows: the remotes of the projects, the GitHub default, and the Azure default when no project has Azure.
    fn account_targets(&self) -> Vec<Target> {
        let configured: Vec<Target> = self
            .list()
            .into_iter()
            .filter_map(|entry| {
                entry.detection.map(|detection| Target {
                    remote: detection.remote,
                    cwd: entry.project.folder,
                })
            })
            .collect();
        let mut targets = configured.clone();
        targets.push(default_github(&self.cwd));
        if !configured
            .iter()
            .any(|target| kind_of(&target.remote) == ProviderKind::Azure)
        {
            targets.push(default_azure(&self.cwd));
        }
        let mut seen: Vec<String> = Vec::new();
        let mut unique: Vec<Target> = Vec::new();
        for target in targets {
            let key = format!(
                "{}/{}",
                kind_of(&target.remote).as_str(),
                token_host(&target.remote)
            );
            if !seen.contains(&key) {
                seen.push(key);
                unique.push(target);
            }
        }
        unique.sort_by(|a, b| kind_of(&b.remote).as_str().cmp(kind_of(&a.remote).as_str()));
        unique
    }

    /// The status of every account. `check_again` drops the Azure credential so the next check asks az again.
    pub fn accounts(&self, check_again: bool) -> Vec<AccountStatus> {
        if check_again {
            self.azure.invalidate();
        }
        self.account_targets()
            .into_iter()
            .map(|target| match self.provider(&target.remote, &target.cwd) {
                Ok(provider) => provider.status(),
                Err(_) => AccountStatus::base(
                    kind_of(&target.remote),
                    remote_host(&target.remote),
                    org_of(&target.remote),
                    AccountState::Unavailable,
                ),
            })
            .collect()
    }

    fn token_target(
        &self,
        kind: ProviderKind,
        host: &str,
        org: Option<&str>,
    ) -> Result<Target, DevopsError> {
        if kind == ProviderKind::Azure && org.is_none() {
            return Err(DevopsError::unavailable(
                "Add an Azure DevOps project before managing its token.",
            ));
        }
        self.account_targets()
            .into_iter()
            .find(|target| {
                kind_of(&target.remote) == kind
                    && remote_host(&target.remote) == host
                    && match &target.remote {
                        DevopsRemote::Github(_) => true,
                        DevopsRemote::Azure(azure) => {
                            org.is_some_and(|org| azure.org.eq_ignore_ascii_case(org))
                        }
                    }
            })
            .ok_or_else(|| DevopsError::unavailable("This DevOps account is no longer available."))
    }

    /// Checks a token against the account and saves it when it works.
    pub fn save_token(
        &self,
        kind: ProviderKind,
        host: &str,
        token: &str,
        org: Option<&str>,
    ) -> Result<AccountStatus, DevopsError> {
        let target = self.token_target(kind, host, org)?;
        let checked = self
            .provider_with(&target.remote, &target.cwd, Some(token.to_owned()))
            .status();
        if checked.state == AccountState::Connected {
            self.tokens
                .set(kind.as_str(), &token_host(&target.remote), token)
                .map_err(DevopsError::unavailable)?;
            return Ok(checked);
        }
        let has_token = self.saved_token(&target.remote)?.is_some();
        Ok(AccountStatus {
            has_token,
            ..checked
        })
    }

    /// Removes the saved token for an account and reports the account as the CLI sees it.
    pub fn remove_token(
        &self,
        kind: ProviderKind,
        host: &str,
        org: Option<&str>,
    ) -> Result<AccountStatus, DevopsError> {
        let target = self.token_target(kind, host, org)?;
        self.tokens
            .remove(kind.as_str(), &token_host(&target.remote))
            .map_err(DevopsError::unavailable)?;
        Ok(self.provider(&target.remote, &target.cwd)?.status())
    }
}

fn org_of(remote: &DevopsRemote) -> Option<String> {
    match remote {
        DevopsRemote::Azure(azure) if !azure.org.is_empty() => Some(azure.org.clone()),
        _ => None,
    }
}
