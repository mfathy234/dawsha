//! Source control status and actions for the Files screen.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use dawsha_git::{repo_status, run_git, run_git_input, RepoStatus, QUICK_TIMEOUT};
use iced::Task;

use super::replace::apply_checked;
pub use super::replace::apply_preview;
use crate::app::{App, Msg};
use crate::files_load::DiskStamp;
use crate::files_ui::{
    ConflictTarget, FilesMsg, ScmAction, ScmBranch, ScmConflict, ScmDiff, ScmMenu, ScmQuickAction,
    ScmResult, ScmUi,
};

const REMOTE_TIMEOUT: Duration = Duration::from_secs(60);
const UNTRACKED_STASH_TIMEOUT: Duration = Duration::from_secs(180);

/// Builds the persisted key for one supervisor session lifetime.
pub fn baseline_key(session: dawsha_core::ids::SessionId, started_at: u64) -> String {
    format!("{}:{started_at}", session.0)
}

/// Records a session's Git baseline after the supervisor reports its working folder.
pub fn record_session_baseline(
    session: dawsha_core::ids::SessionId,
    started_at: u64,
    folder: String,
) -> Task<Msg> {
    let result_folder = folder.clone();
    crate::work::perform(
        async move { dawsha_git::session_baseline(&folder) },
        move |result| Msg::SessionBaselineDone(session, started_at, result_folder, result),
    )
}

/// Attaches a completed baseline to its session and shows it when that session is active in Files.
pub fn session_baseline_loaded(
    app: &mut App,
    session: dawsha_core::ids::SessionId,
    started_at: u64,
    folder: String,
    result: Result<dawsha_git::SessionBaseline, String>,
) -> Task<Msg> {
    let Ok(baseline) = result else {
        return Task::none();
    };
    let baseline_value = serde_json::json!({
        "ref": baseline.reference,
        "at": baseline.at,
        "untracked": baseline.untracked,
    });
    let Some(pane_index) = app.panes.iter().position(|pane| {
        pane.snapshot.session == session
            && pane
                .launch
                .as_ref()
                .is_some_and(|launch| launch.started_at == started_at && launch.cwd == folder)
    }) else {
        return Task::none();
    };
    let key = baseline_key(session, started_at);
    crate::app::prefs::change_settings(app, |settings| {
        settings.session_baselines.insert(key, baseline_value);
    });
    let Some(pane) = app.panes.get_mut(pane_index) else {
        return Task::none();
    };
    pane.baseline = Some(baseline.clone());
    if app.files.folder.as_deref() == Some(folder.as_str())
        && app
            .panes
            .get(app.focused)
            .is_some_and(|focused| focused.snapshot.session == session)
    {
        return show_session_baseline(app, session, started_at, baseline);
    }
    Task::none()
}

/// Shows the baseline owned by a session and starts its bounded status read.
pub(super) fn show_session_baseline(
    app: &mut App,
    session: dawsha_core::ids::SessionId,
    started_at: u64,
    baseline: dawsha_git::SessionBaseline,
) -> Task<Msg> {
    app.files.scm.baseline = Some(baseline.clone());
    app.files.scm.baseline_session = Some((session, started_at));
    load_since_status(app, baseline)
}
const STASH_LIST_FORMAT: &str = "%gd%x09%gs";

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

pub(super) fn wrap_for(folder: String, message: FilesMsg) -> Msg {
    wrap(FilesMsg::ScmFolderDone(folder, Box::new(message)))
}

/// Applies source control messages and starts any repository work off the window thread.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Task<Msg> {
    match message {
        FilesMsg::ScmFolderDone(folder, message) => {
            if !app.files.shows_folder(Some(&folder)) {
                // A commit's answer still settles its dialog: a failed push must not be lost.
                if matches!(
                    *message,
                    FilesMsg::Scm(ScmUi::CommitDone(_) | ScmUi::CommitPushDone(_))
                ) {
                    let Some(shown) = app.files.borrow_folder(&folder) else {
                        return Task::none();
                    };
                    let task = update(app, *message);
                    app.files.return_folder(shown);
                    return task;
                }
                if let Some(state) = app.files.hidden_state_mut(&folder) {
                    state.scm.busy = false;
                    state.scm.baseline_busy = false;
                    state.scm.history_busy = false;
                }
                return Task::none();
            }
            return update(app, *message);
        }
        FilesMsg::Scm(message) => return super::scm_panel::update(app, message),
        FilesMsg::ScmRefresh => {
            let selected = app.files.scm.selected.clone();
            return refresh(app, selected);
        }
        FilesMsg::ScmSelect(path) => {
            app.files.scm.selected = Some(path.clone());
            app.files.scm.history.clear();
            app.files.scm.commit_detail = None;
            app.files.scm.selected_commit = None;
            return Task::batch([refresh(app, Some(path.clone())), history_load(app, path)]);
        }
        FilesMsg::ScmMessage(message) => app.files.scm.commit_message = message,
        FilesMsg::ScmLayout => app.files.scm.side_by_side = !app.files.scm.side_by_side,
        FilesMsg::ScmAction(ScmAction::Discard(path)) => {
            app.files.scm.discard = Some(path);
        }
        FilesMsg::ScmDiscardConfirm(false) => {
            app.files.scm.discard = None;
            app.files.scm.discard_many = None;
        }
        FilesMsg::ScmDiscardConfirm(true) => {
            if let Some(paths) = app.files.scm.discard_many.take() {
                return action(app, ScmAction::DiscardMany(paths));
            }
            let Some(path) = app.files.scm.discard.take() else {
                return Task::none();
            };
            return action(app, ScmAction::Discard(path));
        }
        FilesMsg::ScmAction(operation) => return action(app, operation),
        FilesMsg::ScmReplacement(value) => {
            app.files.scm.replacement = value;
            app.files.scm.replace_preview = None;
        }
        FilesMsg::ScmReplacePreview => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let request = app.files.search.request();
            let replacement = app.files.scm.replacement.clone();
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { dawsha_files::replace_preview(&folder, request, &replacement) },
                move |result| wrap_for(result_folder, FilesMsg::ScmReplacePreviewDone(result)),
            );
        }
        FilesMsg::ScmReplacePreviewDone(result) => match result {
            Ok(preview) if preview.files.is_empty() => {
                app.files.notice = Some("No matches to replace.".to_string());
            }
            Ok(preview) => {
                app.files.scm.replace_preview = Some(preview);
                app.files.shell.replace = Some(crate::files_shell::ReplaceStep::Preview);
            }
            Err(error) => app.files.notice = Some(error),
        },
        FilesMsg::ScmReplaceAll => {
            let (Some(folder), Some(preview)) = (
                app.files.folder.clone(),
                app.files.scm.replace_preview.clone(),
            ) else {
                return Task::none();
            };
            app.files.shell.replace = None;
            app.files.scm.busy = true;
            let result_folder = folder.clone();
            let unsaved = super::shell::unsaved_paths(&app.files);
            let history = app.local_history.clone();
            return crate::work::perform(
                async move { apply_checked(&folder, preview, &unsaved, Some(&history)) },
                move |result| wrap_for(result_folder, FilesMsg::ScmReplaceDone(result)),
            );
        }
        FilesMsg::ScmReplaceDone(result) => {
            app.files.scm.busy = false;
            match result {
                Ok(count) => {
                    app.files.notice = Some(format!(
                        "Changed {count} file{}.",
                        if count == 1 { "" } else { "s" }
                    ));
                    app.files.scm.replace_preview = None;
                    return super::search::rerun(app);
                }
                Err(error) => app.files.notice = Some(error),
            }
        }
        FilesMsg::ScmOpenConflict(path) => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { load_conflict(&folder, &path) },
                move |result| wrap_for(result_folder, FilesMsg::ScmConflictDone(result)),
            );
        }
        FilesMsg::ScmConflictDone(result) => match result {
            Ok(conflict) => app.files.scm.conflict = Some(conflict),
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmResolveConflict(index, resolution) => {
            if let Some(conflict) = &mut app.files.scm.conflict {
                if let Some(choice) = conflict.resolutions.get_mut(index) {
                    *choice = Some(resolution);
                }
            }
        }
        FilesMsg::ScmCancelConflict => app.files.scm.conflict = None,
        FilesMsg::ScmSaveConflict => {
            let (Some(folder), Some(conflict)) =
                (app.files.folder.clone(), app.files.scm.conflict.clone())
            else {
                return Task::none();
            };
            if let ConflictTarget::Editor(bytes) = &conflict.target {
                if dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions) {
                    let text = dawsha_files::merged_text(&conflict.merge, &conflict.resolutions);
                    keep_merge_sides(app, &folder, &conflict.path, bytes);
                    super::disk::take_merge(&mut app.files, &conflict.path, bytes, text);
                    app.files.scm.conflict = None;
                }
                return Task::none();
            }
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { save_conflict(&folder, conflict) },
                move |result| wrap_for(result_folder, FilesMsg::ScmConflictSaved(result)),
            );
        }
        FilesMsg::ScmConflictSaved(result) => match result {
            Ok(path) => {
                app.files.scm.conflict = None;
                app.files.scm.notice = Some(format!("Saved {path}."));
                return refresh(app, None);
            }
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmBranchName(value) => app.files.scm.branch_name = value,
        FilesMsg::ScmBranches => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(async move { list_branches(&folder) }, move |result| {
                wrap_for(result_folder, FilesMsg::ScmBranchesDone(result))
            });
        }
        FilesMsg::ScmBranchesDone(result) => match result {
            Ok(branches) => app.files.scm.branches = branches,
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmQuick(ScmQuickAction::Switch(branch)) => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { super::git_extras::dirty_report(&folder) },
                move |result| wrap_for(result_folder, FilesMsg::ScmSwitchCheckDone(branch, result)),
            );
        }
        FilesMsg::ScmQuick(operation) => return quick_action(app, operation),
        FilesMsg::ScmSwitchCheckDone(branch, result) => match result {
            Ok(report) => {
                if report.modified > 0 || report.untracked > 0 {
                    app.files.scm.dirty_report = Some(report);
                    app.files.scm.pending_switch = Some(branch);
                } else {
                    return quick_action(app, ScmQuickAction::Switch(branch));
                }
            }
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmSwitchUntracked(include) => app.files.scm.switch_untracked = include,
        FilesMsg::ScmSwitchConfirm(false) => app.files.scm.pending_switch = None,
        FilesMsg::ScmSwitchConfirm(true) => {
            let Some(branch) = app.files.scm.pending_switch.take() else {
                return Task::none();
            };
            let include_untracked = app.files.scm.switch_untracked;
            return quick_action(
                app,
                ScmQuickAction::StashAndSwitch(branch, include_untracked),
            );
        }
        FilesMsg::ScmDirtyReport => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { super::git_extras::dirty_report(&folder) },
                move |result| wrap_for(result_folder, FilesMsg::ScmDirtyReportDone(result)),
            );
        }
        FilesMsg::ScmDirtyReportDone(result) => match result {
            Ok(report) => app.files.scm.dirty_report = Some(report),
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmUntrackedFolders => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { super::git_extras::untracked_folders(&folder) },
                move |result| wrap_for(result_folder, FilesMsg::ScmUntrackedFoldersDone(result)),
            );
        }
        FilesMsg::ScmUntrackedFoldersDone(result) => match result {
            Ok(folders) => app.files.scm.untracked_folders = folders,
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmIgnoreFolder(path) => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { super::git_extras::add_git_ignore(&folder, &path) },
                move |result| wrap_for(result_folder, FilesMsg::ScmIgnoreDone(result)),
            );
        }
        FilesMsg::ScmIgnoreDone(result) => match result {
            Ok((entry, added)) => {
                app.files.scm.notice = Some(if added {
                    format!("{} added to .gitignore", entry.trim_matches('/'))
                } else {
                    format!("{} is already in .gitignore", entry.trim_matches('/'))
                });
                let Some(folder) = app.files.folder.clone() else {
                    return Task::none();
                };
                let result_folder = folder.clone();
                return Task::batch([
                    refresh(app, None),
                    crate::work::perform(
                        async move { super::git_extras::untracked_folders(&folder) },
                        move |result| {
                            wrap_for(result_folder, FilesMsg::ScmUntrackedFoldersDone(result))
                        },
                    ),
                ]);
            }
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmHistoryLoad(path) => return history_load(app, path),
        FilesMsg::ScmHistoryDone(path, result) => {
            if app.files.scm.selected.as_deref() != Some(path.as_str()) {
                return Task::none();
            }
            app.files.scm.history_busy = false;
            match result {
                Ok(commits) => app.files.scm.history = commits,
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmCommitLoad(hash, path) => {
            if app.files.scm.selected.as_deref() != Some(path.as_str()) {
                return Task::none();
            }
            app.files.scm.selected_commit = Some(hash.clone());
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let worker_hash = hash.clone();
            let worker_path = path.clone();
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { super::history::file_commit(&folder, &worker_hash, &worker_path) },
                move |result| wrap_for(result_folder, FilesMsg::ScmCommitDone(hash, path, result)),
            );
        }
        FilesMsg::ScmCommitDone(hash, path, result) => {
            if app.files.scm.selected.as_deref() != Some(path.as_str())
                || app.files.scm.selected_commit.as_deref() != Some(hash.as_str())
            {
                return Task::none();
            }
            match result {
                Ok(details) => {
                    app.files.scm.panel.commit_full = false;
                    app.files.scm.panel.commit_text = false;
                    app.files.scm.commit_detail = Some(details);
                }
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmBaseline => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            app.files.scm.baseline_busy = true;
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { dawsha_git::session_baseline(&folder) },
                move |result| wrap_for(result_folder, FilesMsg::ScmBaselineDone(result)),
            );
        }
        FilesMsg::ScmBaselineDone(result) => {
            app.files.scm.baseline_busy = false;
            match result {
                Ok(baseline) => {
                    app.files.scm.baseline = Some(baseline.clone());
                    return load_since_status(app, baseline);
                }
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmBaselineStatusDone(baseline, result) => {
            if app.files.scm.baseline.as_ref() != Some(&baseline) {
                return Task::none();
            }
            app.files.scm.baseline_busy = false;
            match result {
                Ok(status) => app.files.scm.since_status = Some(status),
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmSinceSelect(path) => {
            let (Some(folder), Some(baseline)) =
                (app.files.folder.clone(), app.files.scm.baseline.clone())
            else {
                return Task::none();
            };
            app.files.scm.since_selected = Some(path.clone());
            let worker_path = path.clone();
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { session_diff(&folder, &worker_path, &baseline) },
                move |result| wrap_for(result_folder, FilesMsg::ScmSinceDone(path, result)),
            );
        }
        FilesMsg::ScmSinceDone(path, result) => {
            if app.files.scm.since_selected.as_deref() != Some(path.as_str()) {
                return Task::none();
            }
            match result {
                Ok(diff) => app.files.scm.since_diff = Some(diff),
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ImageBaseLoad(path) => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            app.files.scm.image_base_loading = Some(path.clone());
            app.files.scm.image_base = None;
            let worker_path = path.clone();
            let result_folder = folder.clone();
            return crate::work::perform(
                async move { image_base(&folder, &worker_path) },
                move |result| wrap_for(result_folder, FilesMsg::ImageBaseDone(path, result)),
            );
        }
        FilesMsg::ImageBaseDone(path, result) => {
            if app.files.scm.image_base_loading.as_deref() != Some(path.as_str()) {
                return Task::none();
            }
            app.files.scm.image_base_loading = None;
            match result {
                Ok(bytes) => app.files.scm.image_base = Some((path, bytes)),
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmHunkAction(path, index, stage) => {
            let Some(hunk) = app
                .files
                .scm
                .diff
                .as_ref()
                .and_then(|diff| diff.hunks.get(index))
                .cloned()
            else {
                return Task::none();
            };
            if stage {
                return hunk_action(app, path, hunk, true);
            }
            app.files.scm.pending_hunk = Some((path, hunk));
        }
        FilesMsg::ScmHunkConfirm(false) => app.files.scm.pending_hunk = None,
        FilesMsg::ScmHunkConfirm(true) => {
            let Some((path, hunk)) = app.files.scm.pending_hunk.take() else {
                return Task::none();
            };
            return hunk_action(app, path, hunk, false);
        }
        FilesMsg::ScmDone(result) => {
            app.files.scm.busy = false;
            match result {
                Ok(result) => {
                    app.files.forget_marks();
                    app.files.scm.status = Some(result.status);
                    app.files.scm.diff = result.diff;
                    // A menu names its change by position, which the new diff may have moved.
                    let panel = &mut app.files.scm.panel;
                    if matches!(panel.menu, Some((ScmMenu::Hunk(..), _))) {
                        panel.menu = None;
                    }
                    app.files.scm.notice = result.notice;
                }
                Err(error) => app.files.scm.notice = Some(error),
            }
            if let Some(path) = app.files.active_path().map(str::to_string) {
                if app.files.editors.contains_key(&path) {
                    return super::editor_actions::refresh(app, path);
                }
            }
        }
        _ => return Task::none(),
    }
    Task::none()
}

fn load_since_status(app: &mut App, baseline: dawsha_git::SessionBaseline) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.baseline_busy = true;
    let value = serde_json::json!({ "ref": baseline.reference.clone(), "at": baseline.at, "untracked": baseline.untracked.clone() });
    let result_folder = folder.clone();
    crate::work::perform(
        async move { dawsha_git::session_status(&folder, &value).map(|status| status.status) },
        move |result| {
            wrap_for(
                result_folder,
                FilesMsg::ScmBaselineStatusDone(baseline, result),
            )
        },
    )
}

/// Builds a text diff between one file and a recorded session baseline.
pub fn session_diff(
    folder: &str,
    path: &str,
    baseline: &dawsha_git::SessionBaseline,
) -> Result<ScmDiff, String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let root_path = Path::new(&root);
    let resolved = dawsha_workspace::resolve_project_file(folder, path);
    let (path, missing) = match resolved {
        Ok(target) => (target.real_rel, false),
        Err(error) => match error.missing {
            Some(missing) => (missing.rel, true),
            None => return Err(error.message),
        },
    };
    let current = if missing {
        String::new()
    } else {
        dawsha_workspace::read_project_file(folder, &path)?
            .text
            .ok_or_else(|| format!("Could not read {path} as text."))?
    };
    let base_ref = baseline.reference.as_deref();
    let base_exists = if let Some(reference) = base_ref {
        !run_git(
            root_path,
            &["ls-tree", "-z", reference, "--", &path],
            QUICK_TIMEOUT,
        )?
        .stdout
        .is_empty()
    } else {
        false
    };
    if base_exists {
        let reference = base_ref.unwrap_or("HEAD");
        let base = run_git(
            root_path,
            &["show", &format!("{reference}:{path}")],
            QUICK_TIMEOUT,
        )
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())?;
        let output = run_git(
            root_path,
            &[
                "diff",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--unified=3",
                reference,
                "--",
                &path,
            ],
            QUICK_TIMEOUT,
        )?;
        Ok(ScmDiff {
            base,
            current,
            hunks: hunks(&String::from_utf8_lossy(&output.stdout)),
        })
    } else {
        let rows = current.split_inclusive('\n').collect::<Vec<_>>();
        let count = rows.len();
        let range = if count == 1 {
            "1".to_string()
        } else {
            format!("1,{count}")
        };
        let patch = format!("diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +{range} @@\n{}", rows.iter().map(|line| format!("+{}", line)).collect::<String>());
        Ok(ScmDiff {
            base: String::new(),
            current,
            hunks: hunks(&patch),
        })
    }
}

fn history_load(app: &mut App, path: String) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.history_busy = true;
    let worker_path = path.clone();
    let result_folder = folder.clone();
    crate::work::perform(
        async move { super::history::file_history(&folder, &worker_path) },
        move |result| wrap_for(result_folder, FilesMsg::ScmHistoryDone(path, result)),
    )
}

/// Lists local and remote branches for the Files branch picker.
pub fn list_branches(folder: &str) -> Result<Vec<ScmBranch>, String> {
    let status = repo_status(folder)?;
    let output = run_git(
        Path::new(&status.root),
        &[
            "for-each-ref",
            "--format=%(refname)%09%(HEAD)%09%(committerdate:unix)",
            "--sort=-committerdate",
            "refs/heads",
            "refs/remotes",
        ],
        QUICK_TIMEOUT,
    )?;
    let mut branches: Vec<ScmBranch> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (reference, head) = (fields.next()?, fields.next()?);
            let date = fields
                .next()
                .and_then(|text| text.parse().ok())
                .unwrap_or(0);
            let (remote, name) = if let Some(name) = reference.strip_prefix("refs/heads/") {
                (false, name)
            } else {
                let name = reference.strip_prefix("refs/remotes/")?;
                if name.ends_with("/HEAD") {
                    return None;
                }
                (true, name)
            };
            Some(ScmBranch {
                name: name.to_string(),
                remote,
                current: !remote && head == "*",
                date,
            })
        })
        .collect();
    let local: std::collections::HashSet<String> = branches
        .iter()
        .filter(|branch| !branch.remote)
        .map(|branch| branch.name.clone())
        .collect();
    branches.retain(|branch| {
        !branch.remote
            || branch
                .name
                .split_once('/')
                .is_none_or(|(_, name)| !local.contains(name))
    });
    Ok(branches)
}

fn quick_action(app: &mut App, operation: ScmQuickAction) -> Task<Msg> {
    if app.files.scm.busy {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.busy = true;
    let result_folder = folder.clone();
    crate::work::perform(
        async move { run_quick_action(&folder, operation) },
        move |result| wrap_for(result_folder, FilesMsg::ScmDone(result)),
    )
}

/// Runs one source control bar action and returns the refreshed window model.
pub fn run_quick_action(folder: &str, operation: ScmQuickAction) -> Result<ScmResult, String> {
    let repo_root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let _lock = dawsha_workspace::try_lock_repo(&repo_root)
        .ok_or_else(|| dawsha_workspace::REPO_BUSY.to_string())?;
    let status = repo_status(folder)?;
    let root = Path::new(&status.root);
    let result = match operation {
        ScmQuickAction::Fetch => {
            run_git(root, &["fetch", "--prune"], REMOTE_TIMEOUT).map(|_| "Fetched.".to_string())
        }
        ScmQuickAction::Stash => stash_changes(root),
        ScmQuickAction::StashPop => pop_stash(root),
        ScmQuickAction::Switch(branch) => switch_branch(root, &status, &branch),
        ScmQuickAction::StashAndSwitch(branch, include_untracked) => {
            stash_and_switch(root, &branch, include_untracked)
        }
        ScmQuickAction::Create(branch) => create_branch(root, &branch),
    };
    let notice = Some(result?);
    let status = repo_status(folder)?;
    Ok(ScmResult {
        status,
        diff: None,
        notice,
    })
}

fn valid_branch(root: &Path, name: &str) -> Result<(), String> {
    if name.starts_with('-') || name.trim().is_empty() {
        return Err(format!("\"{name}\" is not a valid branch name."));
    }
    run_git(root, &["check-ref-format", "--branch", name], QUICK_TIMEOUT)
        .map(|_| ())
        .map_err(|_| format!("\"{name}\" is not a valid branch name."))
}

fn switch_args(branch: &ScmBranch) -> Vec<&str> {
    if branch.remote {
        vec!["switch", "--track", &branch.name]
    } else {
        vec!["switch", &branch.name]
    }
}

fn switch_branch(root: &Path, status: &RepoStatus, branch: &ScmBranch) -> Result<String, String> {
    valid_branch(root, &branch.name)?;
    let reference = if branch.remote {
        format!("refs/remotes/{}", branch.name)
    } else {
        format!("refs/heads/{}", branch.name)
    };
    run_git(
        root,
        &["show-ref", "--verify", "--quiet", &reference],
        QUICK_TIMEOUT,
    )
    .map_err(|_| {
        if branch.remote {
            format!("There is no remote branch {}.", branch.name)
        } else {
            format!("There is no local branch {}.", branch.name)
        }
    })?;
    if !status.info.files.is_empty() {
        return Err(
            "You can't switch branches with uncommitted changes. Stash them first.".to_string(),
        );
    }
    run_git(root, &switch_args(branch), REMOTE_TIMEOUT)
        .map(|_| format!("Switched to {}.", branch.name))
}

fn create_branch(root: &Path, branch: &str) -> Result<String, String> {
    valid_branch(root, branch)?;
    run_git(root, &["switch", "-c", branch], REMOTE_TIMEOUT)
        .map(|_| format!("Created and switched to {branch}."))
}

fn stash_and_switch(
    root: &Path,
    branch: &ScmBranch,
    include_untracked: bool,
) -> Result<String, String> {
    valid_branch(root, &branch.name)?;
    let before = stash_tip(root)?;
    let current = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"], QUICK_TIMEOUT)?;
    let current = String::from_utf8_lossy(&current.stdout).trim().to_string();
    let stamp = chrono::Utc::now().format("%Y-%m-%d %H:%M");
    let stash_name = format!("Dawsha: {current} {stamp}");
    let stash_args = if include_untracked {
        vec!["stash", "push", "-u", "-m", &stash_name]
    } else {
        vec!["stash", "push", "-m", &stash_name]
    };
    run_git(
        root,
        &stash_args,
        if include_untracked {
            UNTRACKED_STASH_TIMEOUT
        } else {
            QUICK_TIMEOUT
        },
    )?;
    let stashed = stash_tip(root)? != before;
    match run_git(root, &switch_args(branch), REMOTE_TIMEOUT) {
        Ok(_) => {
            let target = if branch.remote {
                branch
                    .name
                    .split_once('/')
                    .map_or(branch.name.as_str(), |(_, name)| name)
            } else {
                branch.name.as_str()
            };
            let note = if stashed {
                " Your changes are stashed; run \"Apply last stash\" to bring them back."
            } else {
                ""
            };
            Ok(format!("Switched to {target}.{note}"))
        }
        Err(error) if stashed => restore_failed_switch(root, &before, error),
        Err(error) => Err(error),
    }
}

fn restore_failed_switch(root: &Path, before: &str, error: String) -> Result<String, String> {
    match stash_tip(root) {
        Ok(after) if after != before => match run_git(root, &["stash", "pop"], QUICK_TIMEOUT) {
            Ok(_) => Err(error),
            Err(_) => Err(format!("{error}\nYour changes are still in the stash. Use Apply last stash after fixing the problem.")),
        },
        Ok(_) => Err(error),
        Err(stash_error) => Err(format!("Could not check the stash after switching failed: {stash_error}")),
    }
}

fn stash_tip(root: &Path) -> Result<String, String> {
    let output = run_git(root, &["stash", "list", "--format=%H"], QUICK_TIMEOUT)?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string())
}

fn stash_changes(root: &Path) -> Result<String, String> {
    let output = run_git(
        root,
        &["stash", "push", "-u", "-m", "Dawsha: native stash"],
        QUICK_TIMEOUT,
    )?;
    let text = String::from_utf8_lossy(&output.stdout);
    if text.to_lowercase().contains("no local changes") {
        Ok("Nothing to stash.".to_string())
    } else {
        Ok("Changes stashed. Use Apply last stash to bring them back.".to_string())
    }
}

fn pop_stash(root: &Path) -> Result<String, String> {
    let listing = run_git(
        root,
        &["stash", "list", &format!("--format={STASH_LIST_FORMAT}")],
        QUICK_TIMEOUT,
    )?;
    let listing_text = String::from_utf8_lossy(&listing.stdout);
    let subject = listing_text
        .lines()
        .next()
        .and_then(|line| line.split_once('\t').map(|(_, subject)| subject.trim()))
        .filter(|subject| !subject.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "There is no stash to apply.".to_string())?;
    run_git(root, &["stash", "pop"], QUICK_TIMEOUT)
        .map(|_| format!("Applied stash: {subject}"))
        .map_err(|error| format!("{error}\nThe stash was kept so nothing is lost."))
}

pub(super) fn hunk_action(
    app: &mut App,
    path: String,
    hunk: crate::files_ui::ScmHunk,
    stage: bool,
) -> Task<Msg> {
    if app
        .files
        .editors
        .get(&path)
        .is_some_and(crate::app::files::editor::EditorDocument::is_dirty)
    {
        app.files.scm.notice = Some(format!("Save {path} before changing one of its Git hunks."));
        return Task::none();
    }
    if app.files.scm.busy {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.busy = true;
    let result_folder = folder.clone();
    crate::work::perform(
        async move {
            apply_hunk(&folder, &path, &hunk.patch, stage)?;
            read_status(
                &folder,
                Some(&path),
                Some(if stage {
                    format!("Staged one change in {path}.")
                } else {
                    format!("Reverted one change in {path}.")
                }),
            )
        },
        move |result| wrap_for(result_folder, FilesMsg::ScmDone(result)),
    )
}

/// Applies one exact, refreshed hunk to the index or working tree.
pub fn apply_hunk(folder: &str, path: &str, expected: &str, stage: bool) -> Result<(), String> {
    if expected.is_empty()
        || expected.len() > 1024 * 1024
        || !Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err("This change no longer matches. Refresh Changes and try again.".to_string());
    }
    let path = dawsha_workspace::resolve_project_file(folder, path)
        .map_err(|error| error.message)?
        .real_rel;
    let repo_root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let _lock = dawsha_workspace::try_lock_repo(&repo_root)
        .ok_or_else(|| dawsha_workspace::REPO_BUSY.to_string())?;
    let status = repo_status(folder)?;
    let root = Path::new(&status.root);
    let base_ref = merge_base(root)?;
    let untracked = status
        .info
        .files
        .iter()
        .any(|file| file.path == path && file.untracked);
    let diff_text = if untracked {
        let file = dawsha_workspace::read_project_file(folder, &path)?;
        let text = file
            .text
            .ok_or_else(|| format!("Could not read {path} as text."))?;
        untracked_patch(&path, &text)
    } else {
        let args = [
            "diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--unified=3",
            base_ref.as_str(),
            "--",
            &path,
        ];
        String::from_utf8_lossy(&run_git(root, &args, QUICK_TIMEOUT)?.stdout).into_owned()
    };
    let selected = hunks(&diff_text)
        .into_iter()
        .find(|hunk| hunk.patch == expected);
    let Some(selected) = selected else {
        return Err("This change no longer matches. Refresh Changes and try again.".to_string());
    };
    if !stage && !untracked && !diff_text.contains("new file mode ") {
        let original = dawsha_workspace::read_project_file(folder, &path)?;
        let Some(text) = original.text else {
            return Err(format!("Could not read {path} as text."));
        };
        let Some(reverted) = reverse_hunk_text(&text, &selected) else {
            return Err(
                "This change no longer matches. Refresh Changes and try again.".to_string(),
            );
        };
        let checked = dawsha_workspace::read_project_file(folder, &path)?;
        if checked.mtime_ms != original.mtime_ms || checked.text.as_deref() != Some(text.as_str()) {
            return Err(
                "This change no longer matches. Refresh Changes and try again.".to_string(),
            );
        }
        dawsha_workspace::write_project_file(folder, &path, &reverted, original.mtime_ms)
            .map_err(|error| error.message)?;
        return Ok(());
    }
    let prefix = diff_text
        .lines()
        .take_while(|line| !line.starts_with("@@ "))
        .collect::<Vec<_>>()
        .join("\n");
    let patch = format!("{prefix}\n{expected}");
    let operation = if stage { "--cached" } else { "--reverse" };
    run_git_input(
        root,
        &[
            "apply",
            "-p1",
            "--whitespace=nowarn",
            operation,
            "--check",
            "-",
        ],
        patch.as_bytes(),
        QUICK_TIMEOUT,
    )?;
    run_git_input(
        root,
        &["apply", "-p1", "--whitespace=nowarn", operation, "-"],
        patch.as_bytes(),
        QUICK_TIMEOUT,
    )?;
    Ok(())
}

#[derive(Clone)]
struct PatchLine {
    kind: char,
    text: String,
    newline: bool,
    crlf: bool,
}

fn line_ending(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

fn line_content(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

fn reverse_hunk_text(text: &str, hunk: &crate::files_ui::ScmHunk) -> Option<String> {
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let mut patch = Vec::<PatchLine>::new();
    let mut body = hunk.patch.split('\n').skip(1).collect::<Vec<_>>();
    if body.last() == Some(&"") {
        body.pop();
    }
    for line in body {
        if line == "\\ No newline at end of file" {
            let previous = patch.last_mut()?;
            previous.newline = false;
            if previous.crlf {
                previous.text.push('\r');
            }
            previous.crlf = false;
            continue;
        }
        let kind = line.chars().next()?;
        let value = line.strip_prefix(kind)?;
        if !matches!(kind, ' ' | '+' | '-') {
            return None;
        }
        let crlf = value.ends_with('\r');
        patch.push(PatchLine {
            kind,
            text: value.strip_suffix('\r').unwrap_or(value).to_string(),
            newline: true,
            crlf,
        });
    }
    let [_, old_lines, new_start, new_lines] = hunk.coordinates;
    let start = if new_lines > 0 {
        new_start.checked_sub(1)?
    } else {
        new_start
    };
    if start > lines.len() {
        return None;
    }
    let source_rows = patch
        .iter()
        .filter(|row| row.kind != '-')
        .collect::<Vec<_>>();
    let normalized = source_rows.iter().enumerate().any(|(offset, row)| {
        row.newline
            && !row.crlf
            && lines
                .get(start.saturating_add(offset))
                .is_some_and(|line| line_ending(line) == "\r\n")
    });
    let mut output = Vec::<String>::new();
    let mut cursor = start;
    let mut old_count = 0usize;
    let mut index = 0usize;
    while index < patch.len() {
        let row = &patch[index];
        if row.kind == ' ' {
            let line = *lines.get(cursor)?;
            if line_content(line) != row.text || line_ending(line).is_empty() != !row.newline {
                return None;
            }
            output.push(line.to_string());
            cursor = cursor.checked_add(1)?;
            old_count = old_count.checked_add(1)?;
            index += 1;
            continue;
        }
        let mut removed = Vec::new();
        let mut added = Vec::new();
        while index < patch.len() && patch[index].kind != ' ' {
            let change = &patch[index];
            if change.kind == '-' {
                removed.push(change.clone());
            } else {
                let line = *lines.get(cursor)?;
                if line_content(line) != change.text
                    || line_ending(line).is_empty() != !change.newline
                {
                    return None;
                }
                added.push(line);
                cursor = cursor.checked_add(1)?;
            }
            index += 1;
        }
        let nearby = added
            .iter()
            .map(|line| line_ending(line))
            .find(|ending| !ending.is_empty())
            .or_else(|| lines.get(cursor).map(|line| line_ending(line)))
            .or_else(|| {
                cursor
                    .checked_sub(1)
                    .and_then(|at| lines.get(at).map(|line| line_ending(line)))
            })
            .filter(|ending| !ending.is_empty())
            .unwrap_or("\n");
        for (offset, old) in removed.iter().enumerate() {
            let ending = if old.crlf {
                "\r\n"
            } else if normalized {
                added
                    .get(offset)
                    .map(|line| line_ending(line))
                    .filter(|ending| !ending.is_empty())
                    .unwrap_or(nearby)
            } else {
                "\n"
            };
            output.push(format!(
                "{}{}",
                old.text,
                if old.newline { ending } else { "" }
            ));
        }
        old_count = old_count.checked_add(removed.len())?;
    }
    if cursor.checked_sub(start)? != new_lines || old_count != old_lines {
        return None;
    }
    Some(format!(
        "{}{}{}",
        lines[..start].concat(),
        output.concat(),
        lines[cursor..].concat()
    ))
}

fn hunks(diff: &str) -> Vec<crate::files_ui::ScmHunk> {
    let lines: Vec<&str> = diff.split_inclusive('\n').collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| line.starts_with("@@ ").then_some(index))
        .collect();
    let header_end = starts.first().copied().unwrap_or(lines.len());
    let _header = lines[..header_end].concat();
    starts
        .iter()
        .enumerate()
        .filter_map(|(position, start)| {
            let line = lines[*start].trim_end_matches('\n');
            let parts: Vec<&str> = line.split_whitespace().take(3).collect();
            let old = parts.get(1)?.strip_prefix('-')?;
            let new = parts.get(2)?.strip_prefix('+')?;
            let (old_start, old_count) = parse_range(old)?;
            let (new_start, new_count) = parse_range(new)?;
            let end = starts.get(position + 1).copied().unwrap_or(lines.len());
            Some(crate::files_ui::ScmHunk {
                coordinates: [old_start, old_count, new_start, new_count],
                patch: lines[*start..end].concat(),
            })
        })
        .collect()
}

fn parse_range(value: &str) -> Option<(usize, usize)> {
    let (start, count) = value.split_once(',').unwrap_or((value, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}

pub(super) fn refresh(app: &mut App, selected: Option<String>) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.busy = true;
    let result_folder = folder.clone();
    crate::work::perform(
        async move { read_status(&folder, selected.as_deref(), None) },
        move |result| wrap_for(result_folder, FilesMsg::ScmDone(result)),
    )
}

fn action(app: &mut App, action: ScmAction) -> Task<Msg> {
    if app.files.scm.busy {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let selected = app.files.scm.selected.clone();
    let message = app.files.scm.commit_message.clone();
    app.files.scm.busy = true;
    let result_folder = folder.clone();
    let history = app.local_history.clone();
    crate::work::perform(
        async move {
            match &action {
                ScmAction::Discard(path) => {
                    keep_texts(&history, &folder, std::slice::from_ref(path))?;
                }
                ScmAction::DiscardMany(paths) => keep_texts(&history, &folder, paths)?,
                _ => {}
            }
            let notice = run_action(&folder, action, &message)?;
            read_status(&folder, selected.as_deref(), notice)
        },
        move |result| wrap_for(result_folder, FilesMsg::ScmDone(result)),
    )
}

fn read_status(
    folder: &str,
    selected: Option<&str>,
    notice: Option<String>,
) -> Result<ScmResult, String> {
    let status = repo_status(folder)?;
    let diff = selected.and_then(|path| file_diff(&status, path).ok());
    Ok(ScmResult {
        status,
        diff,
        notice,
    })
}

/// Reads Git's base, current, and incoming index stages and builds the merge shown by Files.
pub fn load_conflict(folder: &str, path: &str) -> Result<ScmConflict, String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let read_stage = |stage: &str| -> Result<String, String> {
        let reference = format!(":{stage}:{path}");
        run_git(Path::new(&root), &["show", &reference], QUICK_TIMEOUT)
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .map_err(|_| format!("Could not read the conflict versions for {path}."))
    };
    let merge = dawsha_files::diff3_merge(&read_stage("1")?, &read_stage("2")?, &read_stage("3")?);
    let resolutions = vec![None; dawsha_files::conflict_count(&merge.chunks)];
    Ok(ScmConflict {
        path: path.to_string(),
        merge,
        resolutions,
        target: ConflictTarget::Working(working_stamp(folder, path)),
    })
}

/// Saves a fully resolved conflict through the workspace's guarded project file writer.
pub fn save_conflict(folder: &str, conflict: ScmConflict) -> Result<String, String> {
    if !dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions) {
        return Err("Choose a version for every conflict before saving.".to_string());
    }
    if conflict.target != ConflictTarget::Working(working_stamp(folder, &conflict.path)) {
        return Err(format!(
            "{} changed on disk. Nothing was saved. Open the conflict again.",
            conflict.path
        ));
    }
    let path = Path::new(folder).join(&conflict.path);
    let metadata = std::fs::metadata(&path).map_err(|_| {
        format!(
            "Could not save {}. The file may have changed.",
            conflict.path
        )
    })?;
    let mtime = metadata
        .modified()
        .and_then(|time| {
            time.duration_since(UNIX_EPOCH)
                .map_err(std::io::Error::other)
        })
        .map_err(|_| {
            format!(
                "Could not save {}. The file may have changed.",
                conflict.path
            )
        })?
        .as_secs_f64()
        * 1000.0;
    let text = dawsha_files::merged_text(&conflict.merge, &conflict.resolutions);
    dawsha_workspace::write_project_file(folder, &conflict.path, &text, mtime)
        .map_err(|error| error.message)?;
    Ok(conflict.path)
}

fn working_stamp(folder: &str, path: &str) -> Option<DiskStamp> {
    std::fs::read(Path::new(folder).join(path))
        .ok()
        .map(|bytes| DiskStamp::of(&bytes))
}

/// Loads the text and independently stageable hunks for one changed file.
pub fn file_diff(status: &RepoStatus, path: &str) -> Result<ScmDiff, String> {
    let root = Path::new(&status.root);
    // A file that is gone from disk still has its text on main to show.
    let (path, gone) = match dawsha_workspace::resolve_project_file(&status.root, path) {
        Ok(target) => (target.real_rel, false),
        Err(error) => (
            error
                .missing
                .map(|missing| missing.rel)
                .ok_or(error.message)?,
            true,
        ),
    };
    if status
        .info
        .files
        .iter()
        .any(|file| file.path == path && file.untracked)
    {
        let file = dawsha_workspace::read_project_file(&status.root, &path)?;
        let current = file
            .text
            .ok_or_else(|| format!("Could not read {path} for its diff."))?;
        let patch = untracked_patch(&path, &current);
        return Ok(ScmDiff {
            base: String::new(),
            current,
            hunks: hunks(&patch),
        });
    }
    let base_ref = merge_base(root)?;
    let base = run_git(
        root,
        &["show", &format!("{base_ref}:{path}")],
        QUICK_TIMEOUT,
    )
    .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    .or_else(|error| {
        let listed = run_git(
            root,
            &["ls-tree", "-z", &base_ref, "--", &path],
            QUICK_TIMEOUT,
        )?;
        if listed.stdout.is_empty() && !gone {
            Ok(String::new())
        } else {
            Err(error)
        }
    })?;
    let current = match dawsha_workspace::read_project_file(&status.root, &path) {
        Ok(file) => file
            .text
            .ok_or_else(|| format!("Could not read {path} for its diff."))?,
        Err(_) if gone => String::new(),
        Err(_) => return Err(format!("Could not read {path} for its diff.")),
    };
    let output = run_git(
        root,
        &[
            "diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--unified=3",
            base_ref.as_str(),
            "--",
            &path,
        ],
        QUICK_TIMEOUT,
    )?;
    Ok(ScmDiff {
        base,
        current,
        hunks: hunks(&String::from_utf8_lossy(&output.stdout)),
    })
}

fn untracked_patch(path: &str, current: &str) -> String {
    if current.is_empty() {
        return String::new();
    }
    let rows: Vec<&str> = current.split_inclusive('\n').collect();
    let range = if rows.len() == 1 {
        "1".to_string()
    } else {
        format!("1,{}", rows.len())
    };
    format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +{range} @@\n{}",
        rows.iter().map(|line| format!("+{line}")).collect::<String>()
    )
}

/// Finds the merge base with origin/main, main or master, falling back to HEAD.
pub fn merge_base(root: &Path) -> Result<String, String> {
    if run_git(
        root,
        &["rev-parse", "--verify", "-q", "HEAD"],
        QUICK_TIMEOUT,
    )
    .is_err()
    {
        return Err("This repository has no base commit.".to_string());
    }
    for reference in ["origin/main", "main", "master"] {
        let commit_ref = format!("{reference}^{{commit}}");
        if run_git(
            root,
            &["rev-parse", "--verify", "-q", &commit_ref],
            QUICK_TIMEOUT,
        )
        .is_err()
        {
            continue;
        }
        if let Ok(output) = run_git(root, &["merge-base", "HEAD", reference], QUICK_TIMEOUT) {
            let base = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !base.is_empty() {
                return Ok(base);
            }
        }
    }
    Ok("HEAD".to_string())
}

/// Reads a bounded image snapshot from the merge base after resolving its path inside the project.
pub fn image_base(folder: &str, path: &str) -> Result<Vec<u8>, String> {
    if dawsha_files::PreviewKind::for_path(path) != Some(dawsha_files::PreviewKind::Image) {
        return Err("Not an image.".to_string());
    }
    let rel = match dawsha_workspace::resolve_project_file(folder, path) {
        Ok(target) => target.real_rel,
        Err(error) => error
            .missing
            .map(|missing| missing.rel)
            .ok_or(error.message)?,
    };
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a Git repository.".to_string())?;
    let base = merge_base(Path::new(&root))?;
    let spec = format!("{base}:{rel}");
    let output = run_git(Path::new(&root), &["show", &spec], QUICK_TIMEOUT)
        .map_err(|_| "There is no version of this image on main.".to_string())?;
    if output.stdout.len() > 8 * 1024 * 1024 {
        return Err("The main version is larger than 8 MB, so it is not shown here.".to_string());
    }
    Ok(output.stdout)
}

/// Keeps both sides of an editor merge in Local History, so neither is lost with the choices made.
fn keep_merge_sides(app: &mut App, folder: &str, path: &str, bytes: &[u8]) {
    let mine = app
        .files
        .editors
        .get(path)
        .map(|document| document.editor.text());
    let theirs = dawsha_editor::document::decode(bytes)
        .ok()
        .map(|read| read.text);
    let sides = [
        (mine, dawsha_files::HistorySource::Buffer),
        (theirs, dawsha_files::HistorySource::Disk),
    ];
    for (text, source) in sides {
        if let Some(text) = text {
            app.local_history.record(
                folder,
                path,
                &text,
                dawsha_files::RecordOptions {
                    source,
                    by: None,
                    label: None,
                    at: None,
                },
            );
        }
    }
    if let Err(error) = app.local_history.flush() {
        app.files.notice = Some(format!("Local History could not keep both sides: {error}"));
    }
}

/// Puts the working text of files about to be discarded into Local History. A file that cannot be written there
/// stops the discard; a binary or oversized file has no text to keep.
pub fn keep_texts(
    history: &dawsha_files::HistoryStore,
    folder: &str,
    paths: &[String],
) -> Result<(), String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let prefix = run_git(
        Path::new(folder),
        &["rev-parse", "--show-prefix"],
        QUICK_TIMEOUT,
    )
    .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())?;
    for path in paths {
        let full = Path::new(&root).join(path);
        if !dawsha_core::local_path::is_local(&full) || !full.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&full) else {
            continue;
        };
        let (owner, rel) = path
            .strip_prefix(prefix.as_str())
            .map_or((root.as_str(), path.as_str()), |rel| (folder, rel));
        history.record(
            owner,
            rel,
            &text,
            dawsha_files::RecordOptions {
                source: dawsha_files::HistorySource::You,
                by: None,
                label: Some("Before discard".to_string()),
                at: None,
            },
        );
    }
    history.flush().map_err(|error| {
        format!("Nothing was discarded. Local History could not keep a copy: {error}")
    })
}

/// Puts several files back to the last commit; a new file is deleted.
fn discard_many(folder: &str, root: &Path, paths: &[String]) -> Result<String, String> {
    let status = repo_status(folder)?;
    let mut entries = Vec::new();
    for path in paths {
        let entry = status.info.files.iter().find(|file| &file.path == path);
        entries.push(entry.ok_or_else(|| format!("{path} has no changes to discard."))?);
    }
    let added = |index: char| matches!(index, 'A' | 'R' | 'C');
    let (mut remove, mut restore, mut clean) = (Vec::new(), Vec::new(), Vec::new());
    for entry in entries {
        if entry.untracked {
            clean.push(entry.path.as_str());
        } else if added(entry.index) {
            remove.push(entry.path.as_str());
            if entry.index == 'R' {
                restore.extend(entry.orig_path.as_deref());
            }
        } else {
            restore.push(entry.path.as_str());
        }
    }
    let run = |command: &[&str], files: Vec<&str>| {
        if files.is_empty() {
            return Ok(());
        }
        let mut args = command.to_vec();
        args.push("--");
        args.extend(files);
        run_git(root, &args, QUICK_TIMEOUT).map(|_| ())
    };
    run(&["rm", "-f", "-q"], remove)?;
    run(
        &["restore", "--source=HEAD", "--staged", "--worktree"],
        restore,
    )?;
    run(&["clean", "-f"], clean)?;
    Ok(match paths {
        [path] => format!("Discarded {path}"),
        many => format!("Discarded {} files", many.len()),
    })
}

/// Runs a Git source control action using literal paths and a direct commit message argument.
pub fn run_action(
    folder: &str,
    action: ScmAction,
    message: &str,
) -> Result<Option<String>, String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let _lock = dawsha_workspace::try_lock_repo(&root)
        .ok_or_else(|| dawsha_workspace::REPO_BUSY.to_string())?;
    let root = Path::new(&root);
    match action {
        ScmAction::Stage(path) => run_git(root, &["add", "--", &path], QUICK_TIMEOUT)
            .map(|_| Some(format!("Staged {path}."))),
        ScmAction::Unstage(path) => run_git(root, &["reset", "-q", "--", &path], QUICK_TIMEOUT)
            .map(|_| Some(format!("Unstaged {path}."))),
        ScmAction::StageAll => run_git(root, &["add", "-A"], QUICK_TIMEOUT)
            .map(|_| Some("Staged all changes.".to_string())),
        ScmAction::UnstageAll => run_git(root, &["reset", "-q"], QUICK_TIMEOUT)
            .map(|_| Some("Unstaged all changes.".to_string())),
        ScmAction::Discard(path) => {
            let status = repo_status(folder)?;
            let untracked = status
                .info
                .files
                .iter()
                .any(|file| file.path == path && file.untracked);
            if untracked {
                run_git(root, &["clean", "-f", "--", &path], QUICK_TIMEOUT)?;
            } else {
                run_git(root, &["restore", "--worktree", "--", &path], QUICK_TIMEOUT)?;
            }
            Ok(Some(format!("Discarded {path}.")))
        }
        ScmAction::DiscardMany(paths) => discard_many(folder, root, &paths).map(Some),
        ScmAction::Commit => {
            if message.trim().is_empty() {
                return Err("Enter a commit message.".to_string());
            }
            run_git(root, &["commit", "-m", message], QUICK_TIMEOUT)?;
            Ok(Some("Changes committed.".to_string()))
        }
        ScmAction::Push => {
            run_git(root, &["push"], REMOTE_TIMEOUT).map(|_| Some("Changes pushed.".to_string()))
        }
        ScmAction::Pull => run_git(root, &["pull", "--ff-only"], REMOTE_TIMEOUT)
            .map(|_| Some("Changes pulled.".to_string())),
    }
}
