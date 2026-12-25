//! How long MCP servers took to start, from the logs Claude keeps of them.

use dawsha_timeline::transcript::parse_time;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// The start of a server's log, which is where it connects.
const HEAD_BYTES: u64 = 128 * 1024;
const PREFIX: &str = "mcp-logs-";

/// One server's starts in one project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Starts {
    pub project: String,
    /// The name as its log folder has it.
    pub server: String,
    /// When each start happened and how long it took.
    pub runs: Vec<(i64, u64)>,
}

/// Logs already read, by size, so an unchanged one is not read again.
#[derive(Debug, Default)]
pub struct Seen {
    files: HashMap<PathBuf, (u64, Option<(i64, u64)>)>,
}

/// The time a line says the connection took.
fn connected(line: &str) -> Option<(i64, u64)> {
    if !line.contains("Successfully connected") {
        return None;
    }
    let record: Value = serde_json::from_str(line).ok()?;
    let said = record.get("debug")?.as_str()?;
    let ms = said
        .rsplit_once(" in ")?
        .1
        .strip_suffix("ms")?
        .parse()
        .ok()?;
    let at = parse_time(record.get("timestamp")?.as_str()?)?;
    Some((at, ms))
}

fn first_start(path: &Path) -> Option<(i64, u64)> {
    let file = fs::File::open(path).ok()?;
    BufReader::new(file.take(HEAD_BYTES))
        .lines()
        .map_while(Result::ok)
        .find_map(|line| connected(&line))
}

impl Seen {
    /// The starts since `since` of the servers of each `(project, folder)`, from Claude's cache folder.
    pub fn starts(
        &mut self,
        cache: &Path,
        projects: &[(String, String)],
        since: i64,
    ) -> Vec<Starts> {
        let mut all = Vec::new();
        for (project, folder) in projects {
            let root = cache.join(dawsha_agents::claude::project_slug(folder));
            let Ok(servers) = fs::read_dir(&root) else {
                continue;
            };
            for server in servers.flatten() {
                let name = server.file_name().to_string_lossy().into_owned();
                let Some(name) = name.strip_prefix(PREFIX) else {
                    continue;
                };
                let mut starts = Starts {
                    project: project.clone(),
                    server: name.to_string(),
                    runs: Vec::new(),
                };
                let logs = fs::read_dir(server.path()).into_iter().flatten().flatten();
                for log in logs {
                    let Ok(meta) = log.metadata() else {
                        continue;
                    };
                    let modified = meta
                        .modified()
                        .map(dawsha_sessions::sample::millis)
                        .unwrap_or(0);
                    if modified < since {
                        continue;
                    }
                    let held = self.files.entry(log.path()).or_insert((0, None));
                    if held.1.is_none() && held.0 != meta.len() {
                        *held = (meta.len(), first_start(&log.path()));
                    }
                    starts.runs.extend(held.1.filter(|(at, _)| *at >= since));
                }
                if !starts.runs.is_empty() {
                    all.push(starts);
                }
            }
        }
        all
    }
}
