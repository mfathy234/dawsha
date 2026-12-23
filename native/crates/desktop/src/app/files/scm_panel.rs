//! What the Source control screen does beside git's own actions: opening a changed file, the commit
//! dialog, its pop-ups and the image comparison.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use dawsha_files::{PreviewKind, PreviewState};
use dawsha_git::{repo_status, run_git, QUICK_TIMEOUT};
use iced::Task;

use super::{explorer, scm};
use crate::app::{App, Msg};
use crate::files_ui::{
    CommitDraft, FilesInspectorTab, FilesMode, FilesMsg, ImagePair, ImageView, ScmAction,
    ScmQuickAction, ScmUi,
};

/// Git hooks may run tests, so writing the commit gets a long limit.
const HOOKS_TIMEOUT: Duration = Duration::from_secs(180);

/// Applies one message of the Source control screen.
pub(super) fn update(app: &mut App, message: ScmUi) -> Task<Msg> {
    match message {
        ScmUi::Open(path) => return open(app, path),
        ScmUi::Viewed(path, on) => {
            if on {
                app.files.scm.panel.viewed.insert(path);
            } else {
                app.files.scm.panel.viewed.remove(&path);
            }
        }
        ScmUi::Step(forward) => {
            if let Some(path) = neighbour(app, forward) {
                return open(app, path);
            }
        }
        ScmUi::Folder(path) => {
            let folders = &mut app.files.scm.panel.open_folders;
            if !folders.remove(&path) {
                folders.insert(path);
            }
        }
        ScmUi::Menu(menu) => app.files.scm.panel.menu = Some((menu, app.cursor_position)),
        ScmUi::MenuClose => app.files.scm.panel.menu = None,
        ScmUi::Pick(picked) => {
            app.files.scm.panel.menu = None;
            return super::files_update(app, *picked);
        }
        ScmUi::CommitOpen => {
            let paths = changed(app);
            if !paths.is_empty() {
                app.files.scm.panel.commit = Some(CommitDraft {
                    message: draft_message(&paths),
                    excluded: conflicted(app),
                    ..CommitDraft::default()
                });
            }
        }
        ScmUi::CommitMessage(text) => {
            if let Some(commit) = &mut app.files.scm.panel.commit {
                commit.message = text;
            }
        }
        ScmUi::CommitTick(path) => {
            if let Some(commit) = &mut app.files.scm.panel.commit {
                if !commit.excluded.remove(&path) {
                    commit.excluded.insert(path);
                }
            }
        }
        ScmUi::CommitRun => return commit_run(app, false),
        ScmUi::DiscardTicked => {
            let excluded = app.files.scm.panel.commit.as_ref().map(|c| &c.excluded);
            let ticked: Vec<String> = changed(app)
                .into_iter()
                .filter(|path| excluded.is_some_and(|excluded| !excluded.contains(path)))
                .collect();
            app.files.scm.discard_many = (!ticked.is_empty()).then_some(ticked);
        }
        ScmUi::CommitPushRun => return commit_run(app, true),
        ScmUi::CommitDone(result) => return commit_done(app, result),
        ScmUi::CommitPushDone(result) => return commit_pushed(app, result),
        ScmUi::PushAgain => return push_again(app),
        ScmUi::PushAgainDone(result) => return push_done(app, result),
        ScmUi::CommitText => app.files.scm.panel.commit_text = !app.files.scm.panel.commit_text,
        ScmUi::CommitInline(inline) => app.files.scm.panel.commit_inline = inline,
        ScmUi::CommitShow(path) => {
            app.files.scm.panel.commit_text = false;
            app.files.scm.panel.commit_full = false;
            return read_commit_file(app, path, false);
        }
        ScmUi::CommitFull => {
            app.files.scm.panel.commit_full = true;
            let shown = app
                .files
                .scm
                .commit_detail
                .as_ref()
                .map(|d| d.shown.clone());
            return shown.map_or_else(Task::none, |path| read_commit_file(app, path, true));
        }
        ScmUi::CommitPart(hash, path, whole, result) => {
            let Some(detail) = app.files.scm.commit_detail.as_mut() else {
                return Task::none();
            };
            // An answer for a file the person has since left is dropped.
            if detail.hash != hash || detail.shown != path {
                return Task::none();
            }
            match result {
                Ok(part) => {
                    detail.text = part.text;
                    detail.diff = part.diff;
                    detail.truncated = part.truncated && !whole;
                    detail.binary = part.binary;
                }
                Err(error) => detail.diff = error,
            }
        }
        ScmUi::Touched(touches) => app.files.scm.panel.touches = Some(touches),
        ScmUi::CommitClose => {
            if app.files.scm.panel.commit.as_ref().is_some_and(|c| !c.busy) {
                app.files.scm.panel.commit = None;
            }
        }
        ScmUi::NewBranch(show) => {
            app.files.scm.panel.new_branch = show;
            app.files.location_menu = None;
            if show {
                app.files.scm.branch_name.clear();
                return iced::widget::operation::focus(crate::files_ui::branch_field_id());
            }
        }
        ScmUi::NewBranchCreate => {
            let name = app.files.scm.branch_name.trim().to_string();
            if crate::worktree_picker::branch_name_problem(&name).is_none() {
                app.files.scm.panel.new_branch = false;
                return scm::update(app, FilesMsg::ScmQuick(ScmQuickAction::Create(name)));
            }
        }
        ScmUi::DetailClose => {
            app.files.scm.commit_detail = None;
            app.files.scm.selected_commit = None;
            app.files.scm.panel.commit_text = false;
        }
        ScmUi::Copy(text) => return iced::clipboard::write(text),
        ScmUi::SessionFold => {
            app.files.scm.panel.session_folded = !app.files.scm.panel.session_folded;
        }
        ScmUi::Dismiss => app.files.scm.notice = None,
        ScmUi::ImageRead(path, result) => image_read(app, &path, result),
        ScmUi::ImageCompare(path) => {
            let mode = super::files_update(app, FilesMsg::SetMode(FilesMode::SourceControl));
            let opened = open(app, path);
            if let Some(image) = &mut app.files.scm.panel.image {
                image.comparing = true;
            }
            return Task::batch([mode, opened]);
        }
        ScmUi::ImageToggle => {
            if let Some(image) = &mut app.files.scm.panel.image {
                image.comparing = !image.comparing;
            }
        }
        ScmUi::ImageSplit(split) => {
            if let Some(image) = &mut app.files.scm.panel.image {
                image.split = split.min(100);
            }
        }
        other => return super::review::update(app, other),
    }
    Task::none()
}

/// Whether a message can change which file the diff or the Activity tab should follow.
pub(super) fn follows(message: &FilesMsg) -> bool {
    matches!(
        message,
        FilesMsg::SetMode(_)
            | FilesMsg::ScmRefresh
            | FilesMsg::ActivateTab(_)
            | FilesMsg::CloseTab(_)
            | FilesMsg::InspectorSelect(_)
    )
}

/// Points the diff (Source control) or the commit list (Activity) at the active file.
pub(super) fn follow(app: &mut App) -> Task<Msg> {
    let touches = super::touches::load(app);
    Task::batch([touches, follow_file(app)])
}

fn follow_file(app: &mut App) -> Task<Msg> {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return Task::none();
    };
    if app.files.scm.selected.as_deref() == Some(path.as_str()) {
        return Task::none();
    }
    if app.files.mode == FilesMode::SourceControl {
        if changed(app).contains(&path) {
            return select(app, path);
        }
        return Task::none();
    }
    if app.files.inspector_tab != FilesInspectorTab::Activity {
        return Task::none();
    }
    app.files.scm.selected = Some(path.clone());
    app.files.scm.diff = None;
    app.files.scm.history.clear();
    scm::update(app, FilesMsg::ScmHistoryLoad(path))
}

/// The changed files in the order the list shows them.
fn changed(app: &App) -> Vec<String> {
    app.files
        .scm
        .status
        .as_ref()
        .map_or_else(Vec::new, |status| {
            status
                .info
                .files
                .iter()
                .map(|file| file.path.clone())
                .collect()
        })
}

/// Files still in conflict: left out of a commit until the person ticks them.
fn conflicted(app: &App) -> BTreeSet<String> {
    let files = app.files.scm.status.iter().flat_map(|s| &s.info.files);
    files
        .filter(|file| file.conflicted)
        .map(|file| file.path.clone())
        .collect()
}

fn neighbour(app: &App, forward: bool) -> Option<String> {
    let paths = changed(app);
    let count = paths.len();
    if count == 0 {
        return None;
    }
    let at = paths
        .iter()
        .position(|path| Some(path.as_str()) == app.files.scm.selected.as_deref());
    let next = match (at, forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
    };
    paths.get(next).cloned()
}

fn open(app: &mut App, path: String) -> Task<Msg> {
    let tab = explorer::open(app, &path, None);
    Task::batch([tab, select(app, path)])
}

/// Reads one file of the commit on show, off the window's thread.
fn read_commit_file(app: &mut App, path: String, whole: bool) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(detail) = app.files.scm.commit_detail.as_mut() else {
        return Task::none();
    };
    if !whole {
        detail.shown.clone_from(&path);
        detail.diff = "Loading diff\u{2026}".to_string();
        detail.text = None;
        detail.truncated = false;
        detail.binary = false;
    }
    let hash = detail.hash.clone();
    let (worker_hash, worker_path) = (hash.clone(), path.clone());
    crate::work::perform(
        async move { super::history::commit_file(&folder, &worker_hash, &worker_path, whole) },
        move |result| {
            Msg::Files(FilesMsg::Scm(ScmUi::CommitPart(
                hash.clone(),
                path.clone(),
                whole,
                result,
            )))
        },
    )
}

/// Shows a file's changes: its text diff, or the picture itself for an image.
fn select(app: &mut App, path: String) -> Task<Msg> {
    app.files.scm.since_selected = None;
    app.files.scm.since_diff = None;
    if PreviewKind::for_path(&path) != Some(PreviewKind::Image) {
        app.files.scm.panel.image = None;
        if app.files.scm.selected.as_deref() != Some(path.as_str()) {
            app.files.scm.diff = None;
        }
        let blame = super::review::load_blame(app, path.clone());
        return Task::batch([blame, scm::update(app, FilesMsg::ScmSelect(path))]);
    }
    app.files.scm.selected = Some(path.clone());
    app.files.scm.diff = None;
    app.files.scm.history.clear();
    app.files.scm.commit_detail = None;
    app.files.scm.selected_commit = None;
    app.files.scm.panel.image = Some(ImageView {
        path: path.clone(),
        now: None,
        size: 0,
        base: None,
        comparing: false,
        split: 50,
        error: None,
    });
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let tracked = app.files.scm.status.as_ref().is_some_and(|status| {
        status
            .info
            .files
            .iter()
            .any(|file| file.path == path && !file.untracked)
    });
    let history = scm::update(app, FilesMsg::ScmHistoryLoad(path.clone()));
    let result_folder = folder.clone();
    let worker = path.clone();
    let read = crate::work::perform(
        async move { read_image(&folder, &worker, tracked) },
        move |result| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::ImageRead(path, result))),
    );
    Task::batch([history, read])
}

fn read_image(folder: &str, path: &str, tracked: bool) -> Result<ImagePair, String> {
    let now = match dawsha_files::preview_file(folder, path)? {
        PreviewState::Image { data, .. } => data,
        PreviewState::TooLarge { message } => return Err(message),
        _ => return Err("This file is not a picture that can be shown.".to_string()),
    };
    let base = if tracked {
        Some(scm::image_base(folder, path)?)
    } else {
        None
    };
    Ok((now, base))
}

fn image_read(app: &mut App, path: &str, result: Result<ImagePair, String>) {
    let Some(image) = app.files.scm.panel.image.as_mut() else {
        return;
    };
    if image.path != path {
        return;
    }
    match result {
        Ok((now, base)) => {
            image.size = now.len();
            image.now = Some(iced::widget::image::Handle::from_bytes(now));
            image.base = base.map(iced::widget::image::Handle::from_bytes);
        }
        Err(error) => image.error = Some(error),
    }
}

/// The first draft of a commit message, as the released app writes it.
fn draft_message(paths: &[String]) -> String {
    match paths {
        [] => String::new(),
        [only] => format!("Update {}", only.rsplit('/').next().unwrap_or(only)),
        many => format!("Update {} files", many.len()),
    }
}

fn commit_run(app: &mut App, push: bool) -> Task<Msg> {
    let all = changed(app);
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(commit) = app.files.scm.panel.commit.as_mut() else {
        return Task::none();
    };
    let paths: Vec<String> = all
        .into_iter()
        .filter(|path| !commit.excluded.contains(path))
        .collect();
    if commit.busy || paths.is_empty() {
        return Task::none();
    }
    commit.busy = true;
    commit.error = None;
    commit.unpushed = false;
    let message = commit.message.clone();
    let result_folder = folder.clone();
    if push {
        return crate::work::perform(
            async move { commit_and_push(&folder, &paths, &message) },
            move |result| {
                scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::CommitPushDone(result)))
            },
        );
    }
    crate::work::perform(
        async move { commit_paths(&folder, &paths, &message) },
        move |result| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::CommitDone(result))),
    )
}

fn commit_done(app: &mut App, result: Result<String, String>) -> Task<Msg> {
    match result {
        Ok(hash) => {
            app.files.scm.panel.commit = None;
            app.files.scm.notice = Some(format!("Committed {hash}"));
            let selected = app.files.scm.selected.clone();
            Task::batch([
                scm::refresh(app, selected),
                scm::update(app, FilesMsg::ScmUntrackedFolders),
            ])
        }
        Err(error) => {
            if let Some(commit) = &mut app.files.scm.panel.commit {
                commit.busy = false;
                commit.error = Some(error);
            }
            Task::none()
        }
    }
}

fn commit_pushed(app: &mut App, result: Result<(String, Option<String>), String>) -> Task<Msg> {
    match result {
        Ok((hash, None)) => {
            let task = commit_done(app, Ok(hash.clone()));
            app.files.scm.notice = Some(format!("Committed {hash} and pushed"));
            task
        }
        Ok((hash, Some(error))) => {
            if let Some(commit) = &mut app.files.scm.panel.commit {
                commit.busy = false;
                commit.message.clear();
                commit.unpushed = true;
                commit.error = Some(format!("Committed {hash}, but the push failed.\n{error}"));
            }
            let selected = app.files.scm.selected.clone();
            Task::batch([
                scm::refresh(app, selected),
                scm::update(app, FilesMsg::ScmUntrackedFolders),
            ])
        }
        Err(error) => commit_done(app, Err(error)),
    }
}

fn push_again(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    match &mut app.files.scm.panel.commit {
        Some(commit) if !commit.busy => commit.busy = true,
        _ => return Task::none(),
    }
    let result_folder = folder.clone();
    crate::work::perform(
        async move { scm::run_action(&folder, ScmAction::Push, "").map(|_| ()) },
        move |result| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::PushAgainDone(result))),
    )
}

fn push_done(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    match result {
        Ok(()) => {
            app.files.scm.panel.commit = None;
            app.files.scm.notice = Some("Pushed".to_string());
            let selected = app.files.scm.selected.clone();
            scm::refresh(app, selected)
        }
        Err(error) => {
            if let Some(commit) = &mut app.files.scm.panel.commit {
                commit.busy = false;
                commit.error = Some(format!("The push failed.\n{error}"));
            }
            Task::none()
        }
    }
}

/// Commits, then does a plain push. A failed push leaves the commit and comes back beside its hash.
pub fn commit_and_push(
    folder: &str,
    paths: &[String],
    message: &str,
) -> Result<(String, Option<String>), String> {
    let hash = commit_paths(folder, paths, message)?;
    let pushed = scm::run_action(folder, ScmAction::Push, "");
    Ok((hash, pushed.err()))
}

/// Stages the chosen files and commits them alone; anything else staged stays staged. Returns the
/// new commit's short hash.
pub fn commit_paths(folder: &str, paths: &[String], message: &str) -> Result<String, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Enter a commit message.".to_string());
    }
    let repo = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let _lock = dawsha_workspace::try_lock_repo(&repo)
        .ok_or_else(|| dawsha_workspace::REPO_BUSY.to_string())?;
    let status = repo_status(folder)?;
    let mut wanted = BTreeSet::new();
    let mut renamed_from = BTreeSet::new();
    for path in paths {
        let file = status
            .info
            .files
            .iter()
            .find(|file| &file.path == path)
            .ok_or_else(|| format!("{path} has no changes to commit."))?;
        // Staging it would mark the conflict as resolved, with its markers still in the file.
        if file.conflicted {
            return Err(format!(
                "{path} is still in conflict. Resolve it and stage it first."
            ));
        }
        wanted.insert(path.as_str());
        if let Some(original) = &file.orig_path {
            renamed_from.insert(original.as_str());
        }
    }
    if wanted.is_empty() {
        return Err("Choose at least one file to commit.".to_string());
    }
    let root = Path::new(&status.root);
    let mut add = vec!["add", "-A", "--"];
    add.extend(wanted.iter().copied());
    run_git(root, &add, QUICK_TIMEOUT)?;
    let mut record = vec!["commit", "-m", message, "--"];
    record.extend(wanted.iter().copied());
    record.extend(renamed_from.iter().copied());
    run_git(root, &record, HOOKS_TIMEOUT)?;
    let hash = run_git(root, &["rev-parse", "--short", "HEAD"], QUICK_TIMEOUT)?;
    Ok(String::from_utf8_lossy(&hash.stdout).trim().to_string())
}
