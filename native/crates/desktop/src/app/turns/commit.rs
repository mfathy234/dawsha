//! "Commit this reply": reading what is left to commit, committing only the ticked files, and pushing.

use super::diff::edited_since;
use super::*;

/// What the commit box needs: the reply's files still changed, the branch and the other changes.
#[derive(Debug, Clone)]
pub struct CommitRead {
    files: Vec<CommitFile>,
    branch: String,
    others: usize,
}

pub(super) fn commit_read(
    folder: &str,
    paths: &[String],
    replied: Option<i64>,
) -> Result<CommitRead, String> {
    let status = dawsha_git::repo_status(folder)?;
    let local: Vec<String> = paths
        .iter()
        .filter(|path| is_local(Path::new(path)))
        .cloned()
        .collect();
    let found = dawsha_turns::files::inspect_files(folder, &local);
    let changed: std::collections::HashSet<&str> = status
        .info
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let files: Vec<CommitFile> = local
        .iter()
        .filter_map(|path| found.get(path))
        .filter(|info| changed.contains(info.rel.as_str()))
        .map(|info| {
            let other = edited_since(info.mtime_ms, replied);
            CommitFile {
                path: info.rel.clone(),
                other,
                ticked: !other,
            }
        })
        .collect();
    Ok(CommitRead {
        others: status.info.files.len().saturating_sub(files.len()),
        branch: status.info.branch.clone().unwrap_or_default(),
        files,
    })
}

pub(super) fn commit_open(app: &mut App, key: CardKey) -> Task<Msg> {
    let (Some(folder), Some(summary)) = (folder_of(app, key.0), app.turns.summary(&key)) else {
        return Task::none();
    };
    let paths: Vec<String> = summary.files.iter().map(|file| file.path.clone()).collect();
    let replied = summary.replied_at;
    card(app, &key).commit = Commit::Loading;
    Task::perform(
        async move { commit_read(&folder, &paths, replied) },
        move |result| msg(TurnMsg::CommitRead(key.clone(), result)),
    )
}

pub(super) fn commit_ready(app: &mut App, key: CardKey, result: Result<CommitRead, String>) {
    let message = app
        .turns
        .summary(&key)
        .map(|s| suggest_message(&s.request, &s.answer))
        .unwrap_or_default();
    if !matches!(card(app, &key).commit, Commit::Loading) {
        return;
    }
    let next = match result {
        Ok(read) if read.files.is_empty() => {
            app.status = "These files have no changes left to commit.".into();
            Commit::Closed
        }
        Ok(read) => Commit::Editing(CommitForm {
            message,
            files: read.files,
            branch: read.branch,
            others: read.others,
            busy: false,
            error: None,
        }),
        Err(error) => {
            app.status = error;
            Commit::Closed
        }
    };
    card(app, &key).commit = next;
}

pub(super) fn git(folder: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let output = dawsha_git::run_git(Path::new(folder), args, timeout)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// Stages and commits only the ticked paths; every other change is left as it is. Returns the short hash.
pub fn commit_paths(folder: &str, paths: &[String], message: &str) -> Result<String, String> {
    let root = git(folder, &["rev-parse", "--show-toplevel"], QUICK)?;
    let mut add = vec!["--literal-pathspecs", "add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(&root, &add, QUICK)?;
    let mut commit = vec!["--literal-pathspecs", "commit", "-m", message, "--"];
    commit.extend(paths.iter().map(String::as_str));
    git(&root, &commit, QUICK)?;
    git(&root, &["rev-parse", "--short", "HEAD"], QUICK)
}

const QUICK: Duration = Duration::from_secs(30);

const REMOTE: Duration = Duration::from_secs(120);

pub(super) fn commit_run(app: &mut App, key: CardKey) -> Task<Msg> {
    let Some(folder) = folder_of(app, key.0) else {
        return Task::none();
    };
    let Commit::Editing(form) = &mut card(app, &key).commit else {
        return Task::none();
    };
    let paths: Vec<String> = form
        .files
        .iter()
        .filter(|file| file.ticked)
        .map(|file| file.path.clone())
        .collect();
    let message = form.message.trim().to_string();
    if paths.is_empty() || message.is_empty() || form.busy {
        return Task::none();
    }
    form.busy = true;
    form.error = None;
    Task::perform(
        async move { commit_paths(&folder, &paths, &message) },
        move |result| msg(TurnMsg::Committed(key.clone(), result)),
    )
}

pub(super) fn committed(app: &mut App, key: CardKey, result: Result<String, String>) {
    let entry = card(app, &key);
    let Commit::Editing(form) = &mut entry.commit else {
        return;
    };
    match result {
        Ok(hash) => {
            entry.commit = Commit::Done {
                hash,
                branch: form.branch.clone(),
            };
        }
        Err(error) => {
            form.busy = false;
            form.error = Some(error);
        }
    }
}

pub(super) fn push_run(app: &mut App) -> Task<Msg> {
    let Some(key) = app.turns.push.take() else {
        return Task::none();
    };
    let (Some(folder), Commit::Done { branch, .. }) =
        (folder_of(app, key.0), &card(app, &key).commit)
    else {
        return Task::none();
    };
    let branch = branch.clone();
    Task::perform(
        async move { git(&folder, &["push"], REMOTE).map(|_| ()) },
        move |result| msg(TurnMsg::Pushed(branch.clone(), result)),
    )
}
