//! Finds uncommitted files written during commands in the focused session.

use dawsha_agents::inventory::{CommandWindow, GeneratedFile, SessionCommit};
use dawsha_core::local_path::is_local;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GIT_TIMEOUT: Duration = Duration::from_secs(10);
const GIT_OUTPUT_MAX: usize = 8 * 1024 * 1024;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MTIME_SLACK_MS: i64 = 2_000;
const MAX_CHANGES: usize = 2_000;
const MAX_REPOSITORIES: usize = 6;
const COMMITS_KNOWN: usize = 4_000;
const COMMIT_BEFORE_MS: i64 = 30_000;
const COMMIT_AFTER_MS: i64 = 180_000;

pub(super) fn generated_files(
    folder: &str,
    windows: &[CommandWindow],
    commits: &[SessionCommit],
) -> Vec<GeneratedFile> {
    // A long session runs thousands of commands in a few folders; each folder is looked at once.
    let folders: BTreeSet<&str> = windows
        .iter()
        .map(|window| window.cwd.as_str())
        .chain(commits.iter().map(|commit| commit.cwd.as_str()))
        .collect();
    let mut candidates = vec![folder.to_string()];
    candidates.extend(folders.iter().map(ToString::to_string));
    let real: RealFolders = folders
        .into_iter()
        .map(|cwd| (cwd, real_folder(if cwd.is_empty() { folder } else { cwd })))
        .collect();
    let roots = repository_roots(&candidates);
    if roots.is_empty() {
        return Vec::new();
    }
    let Some(now) = current_time_ms() else {
        return Vec::new();
    };
    let mut found = BTreeMap::<String, bool>::new();
    for root in roots.iter().take(MAX_REPOSITORIES) {
        let root_windows = windows_for_root(windows, root, &real);
        let root_commits = commits_for_root(commits, root, &real);
        let mut changes = Vec::new();
        for commit in &root_commits {
            if valid_sha(&commit.sha) {
                changes.extend(commit_changes(root, &commit.sha));
            }
        }
        let times = root_commits
            .iter()
            .filter(|commit| commit.sha.is_empty())
            .map(|commit| commit.at_ms)
            .filter(|at| *at > 0)
            .collect::<Vec<_>>();
        if !times.is_empty() {
            changes.extend(commits_near(root, &times));
        }
        if !root_windows.is_empty() {
            changes.extend(uncommitted_changes(root, &root_windows, now));
        }
        for entry in changes.into_iter().take(MAX_CHANGES) {
            let Some(file) = confined_file(root, entry) else {
                continue;
            };
            let path = file.path.clone();
            found
                .entry(path)
                .and_modify(|created| *created |= file.created)
                .or_insert(file.created);
        }
    }
    found
        .into_iter()
        .take(MAX_CHANGES)
        .map(|(path, created)| GeneratedFile { path, created })
        .collect()
}

#[derive(Debug, Clone)]
struct StatusEntry {
    path: PathBuf,
    created: bool,
}

fn repository_roots(candidates: &[String]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for candidate in candidates.iter().filter(|value| !value.is_empty()) {
        let candidate = Path::new(candidate);
        let local = is_local(candidate);
        if !local || !candidate.is_absolute() {
            continue;
        }
        let Ok(mut path) = candidate.canonicalize() else {
            continue;
        };
        // A mapped drive or a link can still lead to another computer.
        if !is_local(&path) {
            continue;
        }
        if path.is_file() {
            let Some(parent) = path.parent() else {
                continue;
            };
            path = parent.to_path_buf();
        }
        for _ in 0..40 {
            if path.join(".git").exists() {
                if !roots.contains(&path) && stays_local(&path) {
                    roots.push(path);
                }
                break;
            }
            let Some(parent) = path.parent() else {
                break;
            };
            if parent == path {
                break;
            }
            path = parent.to_path_buf();
        }
    }
    roots
}

/// Whether Git would stay on this PC in `root`: a worktree's `.git` file, and the shared folder it names, can point at a
/// network share, and only opening it would send the user's login there.
fn stays_local(root: &Path) -> bool {
    let link = root.join(".git");
    if link.is_dir() {
        return link.canonicalize().is_ok_and(|real| is_local(&real));
    }
    let Some(folder) = std::fs::read_to_string(&link)
        .ok()
        .and_then(|text| dawsha_git::parse_gitdir_file(&text, root))
        .filter(|folder| is_local(folder))
    else {
        return false;
    };
    match std::fs::read_to_string(folder.join("commondir")) {
        Ok(common) => is_local(Path::new(common.trim())),
        Err(_) => true,
    }
}

fn windows_for_root(
    windows: &[CommandWindow],
    root: &Path,
    real: &RealFolders,
) -> Vec<CommandWindow> {
    windows
        .iter()
        .filter(|window| is_under(real, &window.cwd, root))
        .cloned()
        .collect()
}

fn commits_for_root(
    commits: &[SessionCommit],
    root: &Path,
    real: &RealFolders,
) -> Vec<SessionCommit> {
    commits
        .iter()
        .filter(|commit| is_under(real, &commit.cwd, root))
        .cloned()
        .collect()
}

/// Each folder commands ran in, with the real one behind it.
type RealFolders<'a> = HashMap<&'a str, Option<PathBuf>>;

fn real_folder(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    is_local(path).then(|| path.canonicalize().ok()).flatten()
}

fn is_under(real: &RealFolders, cwd: &str, root: &Path) -> bool {
    real.get(cwd)
        .and_then(Option::as_ref)
        .is_some_and(|folder| folder.starts_with(root))
}

fn valid_sha(sha: &str) -> bool {
    (4..=64).contains(&sha.len()) && sha.chars().all(|character| character.is_ascii_hexdigit())
}

/// The `origin` remote of the repository holding `folder`.
pub(super) fn origin_url(folder: &str) -> Option<String> {
    let roots = repository_roots(&[folder.to_string()]);
    run_git(roots.first()?, ["remote", "get-url", "origin"])
}

pub(super) fn pull_request_url(remote: &str, host: &str, number: u64) -> Option<String> {
    if number == 0 {
        return None;
    }
    let base = remote_base(remote.trim(), host)?;
    match host {
        "github" => Some(format!("{base}/pull/{number}")),
        "azure" => Some(format!("{base}/pullrequest/{number}")),
        _ => None,
    }
}

fn remote_base(remote: &str, host: &str) -> Option<String> {
    let path = if let Some(path) = remote.strip_prefix("git@github.com:") {
        if host == "github" {
            return github_base(path);
        }
        return None;
    } else if let Some(path) = remote.strip_prefix("git@ssh.dev.azure.com:v3/") {
        if host == "azure" {
            return azure_ssh_base(path);
        }
        return None;
    } else {
        let (scheme, remainder) = remote.split_once("://")?;
        if !matches!(scheme, "https" | "http" | "ssh") {
            return None;
        }
        let (authority, path) = remainder.split_once('/')?;
        let authority = authority.rsplit('@').next()?;
        (authority, path)
    };
    if host == "github" && path.0.eq_ignore_ascii_case("github.com") {
        return github_base(path.1);
    }
    if host != "azure" {
        return None;
    }
    let parts = path
        .1
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .split('/')
        .collect::<Vec<_>>();
    let authority = path.0;
    if authority.eq_ignore_ascii_case("dev.azure.com") && parts.len() >= 4 && parts[2] == "_git" {
        return Some(format!(
            "https://dev.azure.com/{}/{}/_git/{}",
            encode_segment(parts[0]),
            encode_segment(parts[1]),
            encode_segment(parts[3]),
        ));
    }
    if authority.eq_ignore_ascii_case("ssh.dev.azure.com") && parts.len() == 4 && parts[0] == "v3" {
        return azure_ssh_base(&parts[1..].join("/"));
    }
    if authority
        .to_ascii_lowercase()
        .ends_with(".visualstudio.com")
        && parts.len() >= 3
        && parts[1] == "_git"
    {
        return Some(format!(
            "https://{}/{}/_git/{}",
            authority,
            encode_segment(parts[0]),
            encode_segment(parts[2]),
        ));
    }
    None
}

fn github_base(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = trimmed.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || !safe_remote_part(owner) || !safe_remote_part(repo) {
        return None;
    }
    Some(format!("https://github.com/{owner}/{repo}"))
}

fn azure_ssh_base(path: &str) -> Option<String> {
    let mut parts = path
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .split('/');
    let organization = parts.next()?;
    let project = parts.next()?;
    let repository = parts.next()?;
    if parts.next().is_some()
        || !safe_remote_part(organization)
        || !safe_remote_part(project)
        || !safe_remote_part(repository)
    {
        return None;
    }
    Some(format!(
        "https://dev.azure.com/{}/{}/_git/{}",
        encode_segment(organization),
        encode_segment(project),
        encode_segment(repository),
    ))
}

fn safe_remote_part(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

fn encode_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'-' | b'~' | b'%') {
            encoded.push(char::from(*byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// What each commit changed, by its repository and id.
type KnownCommits = HashMap<(PathBuf, String), Vec<StatusEntry>>;

/// What a commit changed. A commit never changes, so Git is asked once for each.
fn commit_changes(root: &Path, sha: &str) -> Vec<StatusEntry> {
    static KNOWN: OnceLock<Mutex<KnownCommits>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    let lock = || known.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (root.to_path_buf(), sha.to_string());
    if let Some(changes) = lock().get(&key) {
        return changes.clone();
    }
    let Some(changes) = read_commit(root, sha) else {
        return Vec::new();
    };
    let mut known = lock();
    if known.len() >= COMMITS_KNOWN {
        known.clear();
    }
    known.insert(key, changes.clone());
    changes
}

/// None when Git could not say, which is tried again.
fn read_commit(root: &Path, sha: &str) -> Option<Vec<StatusEntry>> {
    let output = run_git(
        root,
        [
            "show",
            "--no-color",
            "--format=%x1e%ct",
            "--name-status",
            "-M",
            "--root",
            sha,
            "--",
        ],
    );
    output.map(|value| parse_git_log(&value))
}

fn commits_near(root: &Path, times: &[i64]) -> Vec<StatusEntry> {
    let Some(min) = times.iter().min().copied() else {
        return Vec::new();
    };
    let Some(max) = times.iter().max().copied() else {
        return Vec::new();
    };
    let since = format!("--since=@{}", min.saturating_sub(COMMIT_BEFORE_MS) / 1000);
    let until = format!("--until=@{}", max.saturating_add(COMMIT_AFTER_MS) / 1000);
    let output = run_git(
        root,
        [
            "log",
            since.as_str(),
            until.as_str(),
            "--format=%x1e%ct",
            "--name-status",
            "--no-merges",
            "-n",
            "200",
        ],
    );
    let Some(output) = output else {
        return Vec::new();
    };
    output
        .split('\u{1e}')
        .filter_map(|block| {
            let mut lines = block.lines().filter(|line| !line.trim().is_empty());
            let seconds = lines.next()?.trim().parse::<i64>().ok()?;
            let at_ms = seconds.saturating_mul(1000);
            if !times.iter().any(|at| {
                at_ms >= at.saturating_sub(COMMIT_BEFORE_MS)
                    && at_ms <= at.saturating_add(COMMIT_AFTER_MS)
            }) {
                return None;
            }
            Some(parse_git_entries(lines))
        })
        .flatten()
        .collect()
}

fn parse_git_log(output: &str) -> Vec<StatusEntry> {
    output
        .split('\u{1e}')
        .flat_map(|block| parse_git_entries(block.lines()))
        .collect()
}

fn parse_git_entries<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<StatusEntry> {
    lines
        .filter_map(|line| {
            let mut columns = line.trim().split('\t');
            let status = columns.next()?;
            let path = columns.next_back()?;
            if path.is_empty() || status.starts_with('D') {
                return None;
            }
            Some(StatusEntry {
                path: PathBuf::from(path),
                created: status.starts_with('A')
                    || status.starts_with('C')
                    || status.starts_with('R'),
            })
        })
        .collect()
}

fn run_git<const N: usize>(root: &Path, args: [&str; N]) -> Option<String> {
    dawsha_git::check_local(root).ok()?;
    let mut command = Command::new("git");
    command
        .arg("--no-optional-locks")
        .args(dawsha_git::READ_ONLY_SAFE)
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut retained = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let read = stdout.read(&mut chunk).ok()?;
            if read == 0 {
                return Some(retained);
            }
            let keep = GIT_OUTPUT_MAX.saturating_sub(retained.len()).min(read);
            retained.extend_from_slice(&chunk[..keep]);
        }
    });
    let deadline = Instant::now() + GIT_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait().ok()? {
            break status;
        }
        if Instant::now() >= deadline {
            if child.kill().is_err() || child.wait().is_err() {
                return None;
            }
            let _ = reader.join();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if !status.success() {
        return None;
    }
    let bytes = reader.join().ok()??;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn uncommitted_changes(root: &Path, windows: &[CommandWindow], now: i64) -> Vec<StatusEntry> {
    let Some(output) = run_git(
        root,
        ["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    ) else {
        return Vec::new();
    };
    parse_status(&output)
        .into_iter()
        .take(MAX_CHANGES)
        .filter(|entry| file_written_in_window(root, entry, windows, now))
        .collect()
}

fn parse_status(output: &str) -> Vec<StatusEntry> {
    let mut parts = output.split('\0');
    let mut changes = Vec::new();
    while let Some(entry) = parts.next() {
        let mut chars = entry.chars();
        let Some(index_status) = chars.next() else {
            continue;
        };
        let Some(worktree_status) = chars.next() else {
            continue;
        };
        if chars.next() != Some(' ') {
            continue;
        }
        let path = chars.collect::<String>();
        if path.is_empty() {
            continue;
        }
        let renamed = index_status == 'R'
            || worktree_status == 'R'
            || index_status == 'C'
            || worktree_status == 'C';
        if renamed && parts.next().is_none() {
            continue;
        }
        if index_status == 'D' || worktree_status == 'D' {
            continue;
        }
        let created = (index_status == 'A' || worktree_status == 'A')
            || index_status == 'R'
            || worktree_status == 'R'
            || index_status == 'C'
            || worktree_status == 'C'
            || (index_status == '?' && worktree_status == '?');
        changes.push(StatusEntry {
            path: PathBuf::from(path),
            created,
        });
    }
    changes
}

fn file_written_in_window(
    root: &Path,
    entry: &StatusEntry,
    windows: &[CommandWindow],
    now_ms: i64,
) -> bool {
    let Ok(path) = resolve_file(root, &entry.path) else {
        return false;
    };
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    let Some(modified_ms) = system_time_ms(modified) else {
        return false;
    };
    windows.iter().any(|window| {
        let end = if window.ended_at_ms == 0 {
            now_ms
        } else {
            window.ended_at_ms
        };
        modified_ms >= window.started_at_ms.saturating_sub(MTIME_SLACK_MS)
            && modified_ms <= end.saturating_add(MTIME_SLACK_MS)
    })
}

fn confined_file(root: &Path, entry: StatusEntry) -> Option<GeneratedFile> {
    let path = resolve_file(root, &entry.path).ok()?;
    Some(GeneratedFile {
        path: plain_path(&path),
        created: entry.created,
    })
}

fn resolve_file(root: &Path, relative: &Path) -> Result<PathBuf, ()> {
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(());
    }
    let path = root.join(relative).canonicalize().map_err(|_| ())?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(());
    }
    Ok(path)
}

fn current_time_ms() -> Option<i64> {
    system_time_ms(SystemTime::now())
}

fn system_time_ms(time: SystemTime) -> Option<i64> {
    let millis = time.duration_since(UNIX_EPOCH).ok()?.as_millis();
    i64::try_from(millis).ok()
}

fn plain_path(path: &Path) -> String {
    let display = path.to_string_lossy();
    match display.strip_prefix("\\\\?\\") {
        Some(plain) => plain.to_string(),
        None => display.into_owned(),
    }
}
