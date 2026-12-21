//! Claude MCP status parsing, trust checks, and cached status refreshes.

use crate::{normal_path, Server, Status};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A listed server status associated with its config server id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusById {
    /// Server id from the config listing.
    pub id: String,
    /// Health returned by Claude Code.
    pub health: String,
    /// Optional explanation from Claude Code.
    pub reason: Option<String>,
}

/// MCP health value returned by status refreshes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpHealth {
    /// Claude reported a successful connection.
    Connected,
    /// Claude reported a failed connection.
    Failed,
    /// Claude reported an authentication problem.
    Auth,
    /// The project was not trusted, so Claude was not run there.
    Skipped,
}

/// Status details for one server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpStatus {
    /// Health reported by Claude Code.
    pub health: McpHealth,
    /// Optional explanation from Claude Code.
    pub reason: Option<String>,
}

/// A status report and its last successful check time in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpStatusReport {
    /// Status keyed by server id. Unnamed servers have no entry.
    pub by_id: BTreeMap<String, McpStatus>,
    /// Check time, or `None` when no command succeeded.
    pub checked_at: Option<u64>,
    /// Error when no status command succeeded.
    pub error: Option<String>,
}

/// A known project folder used to select Claude status runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusProject {
    /// Project display name.
    pub name: String,
    /// Project folder passed to the command runner.
    pub folder: PathBuf,
}

/// Executes one Claude status command in the supplied working folder.
pub trait StatusCommandRunner {
    /// Runs `claude mcp list` and returns stdout or a user-readable error.
    fn run(&self, cwd: &Path) -> Result<String, String>;
}

/// Per-refresh inputs that control the working folder and cache behavior.
#[derive(Clone, Copy, Debug)]
pub struct StatusRefreshOptions<'a> {
    /// Home folder used for Claude's user-level server check.
    pub home: &'a Path,
    /// Current time in milliseconds.
    pub now: u64,
    /// Whether to bypass the cached report.
    pub force: bool,
}

/// Claude's status cache lifetime in milliseconds.
pub const STATUS_TTL_MS: u64 = 60_000;
const STATUS_PARALLELISM: usize = 3;

/// Parses Claude's `mcp list` output into server status rows.
pub fn parse_status(output: &str) -> Vec<Status> {
    output
        .lines()
        .filter_map(|line| {
            let (name, tail) = line.trim().split_once(": ")?;
            let (_, status) = tail.rsplit_once(" - ")?;
            let (health, reason) = if let Some(reason) = status.strip_prefix("\u{2713}") {
                ("connected", reason.trim().to_string())
            } else if let Some(reason) = status.strip_prefix("\u{26a0}") {
                ("auth", reason.trim().to_string())
            } else if let Some(reason) = status.strip_prefix("!") {
                let reason = reason.trim().to_string();
                (
                    if reason.to_lowercase().contains("auth") {
                        "auth"
                    } else {
                        "failed"
                    },
                    reason,
                )
            } else if status.starts_with("\u{2717}") || status.starts_with("\u{2718}") {
                let reason = status
                    .chars()
                    .skip(1)
                    .collect::<String>()
                    .trim()
                    .to_string();
                (
                    if reason.to_lowercase().contains("auth") {
                        "auth"
                    } else {
                        "failed"
                    },
                    reason,
                )
            } else {
                return None;
            };
            Some(Status {
                name: name.to_string(),
                health: health.into(),
                reason: if health == "connected" || reason.is_empty() {
                    None
                } else {
                    Some(reason)
                },
            })
        })
        .collect()
}

/// Checks whether Claude recorded trust for a project folder.
pub fn folder_trusted(claude_json_text: Option<&str>, folder: &Path) -> bool {
    let Some(text) = claude_json_text else {
        return false;
    };
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(projects) = root.get("projects").and_then(Value::as_object) else {
        return false;
    };
    let wanted = normal_path(folder);
    projects.iter().any(|(path, value)| {
        normal_path(Path::new(path)) == wanted
            && value.get("hasTrustDialogAccepted").and_then(Value::as_bool) == Some(true)
    })
}

/// Maps home and project status runs onto Claude servers; later project runs override home results.
pub fn status_by_id(
    servers: &[Server],
    runs: &[(Option<PathBuf>, Vec<Status>)],
) -> Vec<StatusById> {
    let mut result = BTreeMap::new();
    for (folder, statuses) in runs {
        for server in servers.iter().filter(|server| server.agent == "claude") {
            let visible = if server.id.starts_with("claude:user:") {
                true
            } else if let Some(path) = folder {
                let id = normal_path(path);
                server.id.starts_with(&format!("claude:local:{id}:"))
                    || server.id.starts_with(&format!("claude:mcpjson:{id}:"))
            } else {
                false
            };
            if let Some(status) = visible
                .then(|| statuses.iter().find(|row| row.name == server.name))
                .flatten()
            {
                result.insert(
                    server.id.clone(),
                    StatusById {
                        id: server.id.clone(),
                        health: status.health.clone(),
                        reason: status.reason.clone(),
                    },
                );
            }
        }
    }
    result.into_values().collect()
}

#[derive(Clone)]
struct CachedReport {
    at: u64,
    key: String,
    report: McpStatusReport,
}

/// Per-caller status cache, allowing callers to isolate tests and app sessions.
#[derive(Default)]
pub struct StatusCache {
    cached: Option<CachedReport>,
}

impl StatusCache {
    /// Creates an empty status cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the cached report.
    pub fn clear(&mut self) {
        self.cached = None;
    }

    /// Runs Claude status checks, honoring project trust and the one-minute cache.
    pub fn refresh<R, F>(
        &mut self,
        servers: &[Server],
        projects: &[StatusProject],
        options: StatusRefreshOptions<'_>,
        runner: &R,
        trusted: F,
    ) -> McpStatusReport
    where
        R: StatusCommandRunner + Sync,
        F: Fn(&Path) -> bool,
    {
        let StatusRefreshOptions { home, now, force } = options;
        let claude: Vec<_> = servers
            .iter()
            .filter(|server| server.agent == "claude")
            .collect();
        let used: Vec<_> = projects
            .iter()
            .filter(|project| {
                claude.iter().any(|server| {
                    server
                        .id
                        .contains(&format!(":{}:", normal_path(&project.folder)))
                })
            })
            .collect();
        let key = format!(
            "{}|{}",
            normal_path(home),
            used.iter()
                .map(|p| normal_path(&p.folder))
                .collect::<Vec<_>>()
                .join("|")
        );
        if !force {
            if let Some(cached) = &self.cached {
                if cached.key == key && now.saturating_sub(cached.at) < STATUS_TTL_MS {
                    return cached.report.clone();
                }
            }
        }
        let (checked, skipped): (Vec<_>, Vec<_>) = used
            .iter()
            .copied()
            .partition(|project| trusted(&project.folder));
        let mut by_id = BTreeMap::new();
        let mut succeeded = false;
        let mut first_error = None;
        let mut runs = vec![(None, home.to_path_buf())];
        runs.extend(
            checked
                .iter()
                .map(|project| (Some(normal_path(&project.folder)), project.folder.clone())),
        );
        let results = runs
            .chunks(STATUS_PARALLELISM)
            .flat_map(|batch| {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = batch
                        .iter()
                        .map(|(folder_id, cwd)| {
                            scope.spawn(move || (folder_id.clone(), runner.run(cwd)))
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|handle| match handle.join() {
                            Ok(result) => result,
                            Err(_) => (
                                None,
                                Err("Claude Code could not report its servers.".into()),
                            ),
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        for (folder_id, result) in results {
            match result {
                Ok(output) => {
                    succeeded = true;
                    for status in parse_status(&output) {
                        for server in &claude {
                            let visible = server.id.starts_with("claude:user:")
                                || folder_id.as_ref().is_some_and(|id| {
                                    server.id.starts_with(&format!("claude:local:{id}:"))
                                        || server.id.starts_with(&format!("claude:mcpjson:{id}:"))
                                });
                            if visible && server.name == status.name {
                                by_id.insert(
                                    server.id.clone(),
                                    McpStatus {
                                        health: match status.health.as_str() {
                                            "connected" => McpHealth::Connected,
                                            "auth" => McpHealth::Auth,
                                            _ => McpHealth::Failed,
                                        },
                                        reason: status.reason.clone(),
                                    },
                                );
                            }
                        }
                    }
                }
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        for project in skipped {
            let id = normal_path(&project.folder);
            for server in &claude {
                if server.id.starts_with(&format!("claude:local:{id}:"))
                    || server.id.starts_with(&format!("claude:mcpjson:{id}:"))
                {
                    by_id.insert(
                        server.id.clone(),
                        McpStatus {
                            health: McpHealth::Skipped,
                            reason: Some("Folder not trusted".into()),
                        },
                    );
                }
            }
        }
        let report = McpStatusReport {
            by_id,
            checked_at: succeeded.then_some(now),
            error: (!succeeded).then_some(first_error).flatten(),
        };
        if report.error.is_none() {
            self.cached = Some(CachedReport {
                at: now,
                key,
                report: report.clone(),
            });
        }
        report
    }
}
