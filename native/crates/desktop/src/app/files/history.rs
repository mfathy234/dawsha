//! Read-only file commit history, commit metadata, and snapshots from Git.

use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const MAX_DIFF_BYTES: usize = 4 * 1024 * 1024;
const DIFF_TIMEOUT: Duration = Duration::from_secs(15);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One commit that changed a project file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCommit {
    /// Full commit id.
    pub hash: String,
    /// Short commit id for the window.
    pub short: String,
    /// Commit author.
    pub author: String,
    /// Unix time in seconds.
    pub authored_at: u64,
    /// Subject line.
    pub subject: String,
}

/// Metadata and the file snapshot selected in the commit detail view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCommitDetails {
    /// Full commit id.
    pub hash: String,
    /// Author name and email.
    pub author: String,
    /// Commit author timestamp.
    pub authored_at: u64,
    /// Who committed it and when, when that is not the author.
    pub committer: Option<(String, u64)>,
    /// Parent commit ids.
    pub parents: Vec<String>,
    /// Subject and body.
    pub message: String,
    /// Branches that contain this commit.
    pub branches: Vec<String>,
    /// Local refs and tags pointing at this commit.
    pub refs: Vec<String>,
    /// Number of files changed by this commit.
    pub files_changed: usize,
    /// Paths and line totals changed by this commit.
    pub files: Vec<CommitFileChange>,
    /// Lines added across the commit.
    pub added: u64,
    /// Lines removed across the commit.
    pub removed: u64,
    /// The file whose diff and content are held.
    pub shown: String,
    /// Full text content when it is valid UTF-8 and no larger than 1 MB.
    pub text: Option<String>,
    /// Bounded commit diff for this file.
    pub diff: String,
    /// Whether the diff was shortened at 4 MB.
    pub truncated: bool,
    /// Whether Git reports a binary patch.
    pub binary: bool,
}

/// One path changed by a commit and its text line totals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFileChange {
    /// Repository relative path at this commit.
    pub path: String,
    /// A, M or D: added, changed or removed by this commit.
    pub status: char,
    /// Added lines, or none for binary data.
    pub added: Option<u64>,
    /// Removed lines, or none for binary data.
    pub removed: Option<u64>,
}

/// Reads the latest 20 commits touching a confined project-relative file.
pub fn file_history(folder: &str, path: &str) -> Result<Vec<FileCommit>, String> {
    validate_path(path)?;
    let path = dawsha_workspace::resolve_project_file(folder, path)
        .map_err(|error| error.message)?
        .real_rel;
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let output = run_git(
        Path::new(&root),
        &[
            "log",
            "-n",
            "20",
            "--format=%H%x1f%h%x1f%an%x1f%at%x1f%s%x1e",
            "--",
            &path,
        ],
        QUICK_TIMEOUT,
    )?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .split('\u{1e}')
        .filter_map(|record| {
            let fields: Vec<&str> = record.trim().split('\u{1f}').collect();
            Some(FileCommit {
                hash: (*fields.first()?).to_string(),
                short: (*fields.get(1)?).to_string(),
                author: (*fields.get(2)?).to_string(),
                authored_at: fields.get(3)?.parse().ok()?,
                subject: fields.get(4).copied().unwrap_or_default().to_string(),
            })
        })
        .collect())
}

/// The last commits that touched the file. A folder without Git or without a commit has none.
pub fn commit_versions(
    folder: &str,
    path: &str,
) -> Result<Vec<dawsha_files::HistoryVersion>, String> {
    // Before any look at the disk: a network path must not even be asked for.
    validate_path(path)?;
    let has_commits = dawsha_git::repo_root(folder).is_some_and(dawsha_git::has_head);
    if !has_commits || !std::path::Path::new(folder).join(path).exists() {
        return Ok(Vec::new());
    }
    Ok(file_history(folder, path)?
        .into_iter()
        .map(|commit| dawsha_files::HistoryVersion {
            id: format!("git:{}", commit.short),
            at: commit.authored_at.saturating_mul(1000),
            source: dawsha_files::HistorySource::Git,
            by: Some(commit.author),
            label: Some(format!("{} {}", commit.short, commit.subject)),
            size: 0,
        })
        .collect())
}

/// Reads commit metadata, the selected file diff, and its content at that commit.
pub fn file_commit(folder: &str, hash: &str, path: &str) -> Result<FileCommitDetails, String> {
    validate_hash(hash)?;
    validate_path(path)?;
    let path = dawsha_workspace::resolve_project_file(folder, path)
        .map_err(|error| error.message)?
        .real_rel;
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let root_path = Path::new(&root);
    let meta = run_git(
        root_path,
        &[
            "show",
            "--no-patch",
            "--format=%H%x1f%an%x1f%ae%x1f%at%x1f%P%x1f%cn%x1f%ce%x1f%ct%x1f%s%x1f%b",
            hash,
        ],
        QUICK_TIMEOUT,
    )?;
    let meta_text = String::from_utf8_lossy(&meta.stdout);
    let fields: Vec<&str> = meta_text.trim_end_matches('\n').split('\u{1f}').collect();
    if fields.len() < 10 {
        return Err("Could not read this commit's details.".to_string());
    }
    let refs = run_git(
        root_path,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "--points-at",
            hash,
            "refs/heads",
            "refs/tags",
        ],
        QUICK_TIMEOUT,
    )?;
    let branches = run_git(
        root_path,
        &["branch", "--contains", hash, "--format=%(refname:short)"],
        QUICK_TIMEOUT,
    )?;
    let stats = run_git(
        root_path,
        &[
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--numstat",
            "-r",
            "-z",
            hash,
        ],
        QUICK_TIMEOUT,
    )?;
    let mut files = parse_stats(&String::from_utf8_lossy(&stats.stdout));
    let states = run_git(
        root_path,
        &[
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--name-status",
            "--no-renames",
            "-r",
            "-z",
            hash,
        ],
        QUICK_TIMEOUT,
    )?;
    let states = String::from_utf8_lossy(&states.stdout).into_owned();
    let mut pairs = states.split('\0');
    while let (Some(state), Some(name)) = (pairs.next(), pairs.next()) {
        if let Some(file) = files.iter_mut().find(|file| file.path == name) {
            file.status = state.chars().next().unwrap_or('M');
        }
    }
    let files_changed = files.len();
    let added = files
        .iter()
        .filter_map(|file| file.added)
        .fold(0_u64, u64::saturating_add);
    let removed = files
        .iter()
        .filter_map(|file| file.removed)
        .fold(0_u64, u64::saturating_add);
    let part = commit_part(root_path, hash, &path, MAX_DIFF_BYTES)?;
    let authored_at = fields[3]
        .parse()
        .map_err(|_| "Could not read this commit's date.".to_string())?;
    Ok(FileCommitDetails {
        hash: fields[0].to_string(),
        author: format!("{} <{}>", fields[1], fields[2]),
        authored_at,
        parents: fields[4].split_whitespace().map(str::to_string).collect(),
        committer: (fields[5] != fields[1] || fields[6] != fields[2]).then(|| {
            let committer = format!("{} <{}>", fields[5], fields[6]);
            (committer, fields[7].parse().unwrap_or(authored_at))
        }),
        message: if fields[9].trim().is_empty() {
            fields[8].to_string()
        } else {
            format!("{}\n\n{}", fields[8], fields[9].trim())
        },
        branches: lines(&String::from_utf8_lossy(&branches.stdout)),
        refs: lines(&String::from_utf8_lossy(&refs.stdout)),
        files_changed,
        files,
        added,
        removed,
        shown: path,
        text: part.text,
        binary: part.binary,
        diff: part.diff,
        truncated: part.truncated,
    })
}

/// One file of a commit: its diff and its content there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPart {
    pub text: Option<String>,
    pub diff: String,
    pub truncated: bool,
    pub binary: bool,
}

/// Reads another file of the commit on show. Only Git objects are read, so a file that is gone today still opens.
/// `whole` asks for the diff without the usual limit.
pub fn commit_file(
    folder: &str,
    hash: &str,
    path: &str,
    whole: bool,
) -> Result<CommitPart, String> {
    validate_hash(hash)?;
    validate_path(path)?;
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let limit = if whole {
        MAX_DIFF_BYTES.saturating_mul(16)
    } else {
        MAX_DIFF_BYTES
    };
    commit_part(Path::new(&root), hash, path, limit)
}

fn commit_part(root: &Path, hash: &str, path: &str, limit: usize) -> Result<CommitPart, String> {
    let (diff, truncated) = git_text_bounded(
        root,
        &[
            "show",
            "--no-color",
            "--format=",
            "--no-ext-diff",
            "--unified=3",
            hash,
            "--",
            path,
        ],
        limit,
    )?;
    let tree = run_git(root, &["ls-tree", "-z", hash, "--", path], QUICK_TIMEOUT)?;
    let text = if tree.stdout.is_empty() {
        None
    } else {
        let spec = format!("{hash}:{path}");
        let output = run_git(root, &["show", &spec], QUICK_TIMEOUT)?;
        if output.stdout.len() > 1024 * 1024 || output.stdout.contains(&0) {
            None
        } else {
            String::from_utf8(output.stdout).ok()
        }
    };
    Ok(CommitPart {
        text,
        binary: diff.contains("Binary files ") || diff.contains("GIT binary patch"),
        diff,
        truncated,
    })
}

fn git_text_bounded(root: &Path, args: &[&str], limit: usize) -> Result<(String, bool), String> {
    dawsha_git::check_local(root)?;
    let mut command = Command::new("git");
    command
        .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
        .args(dawsha_git::READ_ONLY_SAFE)
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command
        .spawn()
        .map_err(|_| "Could not start Git to read this commit diff.".to_string())?;
    let Some(mut stdout) = child.stdout.take() else {
        stop_child(
            &mut child,
            "Could not stop Git after its output pipe failed.",
        )?;
        return Err("Could not read this commit diff.".to_string());
    };
    let (sender, receiver) = mpsc::channel();
    let read_limit = limit.saturating_add(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout
            .by_ref()
            .take(u64::try_from(read_limit).unwrap_or(u64::MAX))
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = sender.send(result);
    });
    let bytes = match receiver.recv_timeout(DIFF_TIMEOUT) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) => {
            stop_child(
                &mut child,
                "Could not stop Git after reading its output failed.",
            )?;
            return Err("Could not read this commit diff.".to_string());
        }
        Err(_) => {
            stop_child(&mut child, "Could not stop Git after its time limit.")?;
            return Err("Git took too long to read this commit diff.".to_string());
        }
    };
    let truncated = bytes.len() > limit;
    if truncated {
        match child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => {
                stop_child(
                    &mut child,
                    "Could not stop Git after reaching the diff limit.",
                )?;
            }
            Err(_) => {
                stop_child(
                    &mut child,
                    "Could not stop Git after checking its status failed.",
                )?;
                return Err("Could not check Git after reading the diff.".to_string());
            }
        }
    } else {
        let deadline = Instant::now() + DIFF_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err("Could not read this commit diff.".to_string()),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                Ok(None) => {
                    stop_child(&mut child, "Could not stop Git after its time limit.")?;
                    return Err("Git took too long to read this commit diff.".to_string());
                }
                Err(_) => {
                    stop_child(
                        &mut child,
                        "Could not stop Git after checking its status failed.",
                    )?;
                    return Err("Could not check Git after reading the diff.".to_string());
                }
            }
        }
    }
    let shown = bytes.get(..limit).unwrap_or(bytes.as_slice());
    Ok((String::from_utf8_lossy(shown).into_owned(), truncated))
}

fn stop_child(child: &mut std::process::Child, message: &str) -> Result<(), String> {
    child.kill().map_err(|_| message.to_string())?;
    child.wait().map_err(|_| message.to_string())?;
    Ok(())
}

fn lines(value: &str) -> Vec<String> {
    value
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_stats(value: &str) -> Vec<CommitFileChange> {
    let mut records = value.split('\0').peekable();
    let mut files = Vec::new();
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        let mut fields = record.splitn(3, '\t');
        let Some(insertions) = fields.next() else {
            continue;
        };
        let Some(deletions) = fields.next() else {
            continue;
        };
        let Some(mut path) = fields.next() else {
            continue;
        };
        if path.is_empty() {
            if records.next().is_none() {
                break;
            }
            let Some(renamed) = records.next() else {
                break;
            };
            path = renamed;
        }
        files.push(CommitFileChange {
            status: 'M',
            path: path.to_string(),
            added: insertions.parse::<u64>().ok(),
            removed: deletions.parse::<u64>().ok(),
        });
    }
    files
}

fn validate_hash(hash: &str) -> Result<(), String> {
    if (7..=40).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("That commit hash is not valid.".to_string())
    }
}

fn validate_path(path: &str) -> Result<(), String> {
    let value = Path::new(path);
    if path.is_empty()
        || value.is_absolute()
        || value
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
        || path.contains('\0')
    {
        Err("That file path is not valid.".to_string())
    } else {
        Ok(())
    }
}
