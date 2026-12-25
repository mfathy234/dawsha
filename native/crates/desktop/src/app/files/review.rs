//! The review features of Source control: every checkout's changes, comments on lines, sending them to a
//! session, and which session wrote the chosen file's lines.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use dawsha_core::local_path::is_local;
use dawsha_git::repo_status;
use dawsha_status::activity::{collect_edits, BlameSource, TimelineEvent};
use dawsha_timeline::log_tail::LogRequest;
use dawsha_timeline::timeline::TimelineKind;
use iced::Task;

use super::{scm, scm_panel};
use crate::app::{App, Msg};
use crate::files_ui::{
    letter_code, same_folder, FilesMode, FilesMsg, ReviewFile, ReviewGroup, ReviewSession, ScmMenu,
    ScmUi,
};
use crate::pane::Kind;
use crate::review_drafts::{self, DraftStatus, ReviewDraft};

const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |age| u64::try_from(age.as_millis()).unwrap_or(u64::MAX))
}

/// The agent sessions in the window, with the folder each one works in.
fn sessions(app: &App) -> Vec<ReviewSession> {
    app.panes
        .iter()
        .filter(|pane| pane.kind != Kind::Shell && !pane.ended())
        .filter_map(|pane| {
            Some(ReviewSession {
                session: pane.snapshot.session,
                title: pane.name.clone(),
                kind: pane.kind,
                folder: pane.launch.as_ref()?.cwd.clone(),
            })
        })
        .collect()
}

/// The sessions working in the checkout the Files screen shows.
pub fn live_sessions(app: &App) -> Vec<ReviewSession> {
    let folder = app.files.folder.as_deref();
    sessions(app)
        .into_iter()
        .filter(|session| same_folder(Some(&session.folder), folder))
        .collect()
}

/// Lines of the new version that the change added or rewrote, counted from one.
pub fn added_lines(base: &str, current: &str) -> BTreeSet<usize> {
    dawsha_editor::inline_diff(base, current)
        .into_iter()
        .filter(|part| part.change != dawsha_editor::LineChange::Same)
        .filter(|part| part.change != dawsha_editor::LineChange::Removed)
        .filter_map(|part| part.other_index.map(|at| at + 1))
        .collect()
}

pub(super) fn update(app: &mut App, message: ScmUi) -> Task<Msg> {
    match message {
        ScmUi::Scope(all) => {
            app.files.scm.panel.all = all;
            if all {
                app.files.scm.panel.groups = None;
                return load_groups(app);
            }
        }
        ScmUi::Groups(groups) => app.files.scm.panel.groups = Some(groups),
        ScmUi::OpenAcross(folder, path) => return open_across(app, folder, path),
        ScmUi::Jump(session) => {
            if let Some(index) = app
                .panes
                .iter()
                .position(|pane| pane.snapshot.session == session)
            {
                return Task::batch([
                    Task::done(Msg::Sessions(crate::app::sessions::SessionsMsg::Show)),
                    Task::done(Msg::Focus(index)),
                ]);
            }
            app.files.scm.notice = Some("That session is not open any more.".to_string());
        }
        ScmUi::CommentAdd(path, line) => add(app, path, line),
        ScmUi::CommentEdit(id) => {
            if app
                .files
                .scm
                .panel
                .editing
                .as_ref()
                .is_some_and(|open| open.id == id)
            {
                return Task::none();
            }
            keep_editing(app);
            let draft = app
                .settings
                .review_drafts
                .iter()
                .find(|draft| draft.id == id && draft.status == DraftStatus::Open)
                .cloned();
            let elsewhere = draft
                .as_ref()
                .filter(|draft| app.files.scm.selected.as_ref() != Some(&draft.path))
                .map(|draft| draft.path.clone());
            app.files.scm.panel.editing = draft.map(typed_back);
            if let Some(path) = elsewhere {
                return scm_panel::update(app, ScmUi::Open(path));
            }
        }
        ScmUi::CommentText(text) => {
            if let Some(draft) = &mut app.files.scm.panel.editing {
                draft.text = text.chars().take(4000).collect();
            }
        }
        ScmUi::CommentSave => save(app),
        ScmUi::CommentCancel => cancel(app),
        ScmUi::CommentDelete(id) => ask_delete(app, id),
        ScmUi::CommentDeleteConfirm(yes) => {
            if let Some((id, _)) = app.files.scm.panel.pending_delete.take().filter(|_| yes) {
                app.files.scm.panel.editing = None;
                store(app, |drafts| drafts.retain(|draft| draft.id != id));
            }
        }
        ScmUi::CommentJump(id) => {
            let path = app
                .settings
                .review_drafts
                .iter()
                .find(|draft| draft.id == id)
                .map(|draft| draft.path.clone());
            if let Some(path) = path {
                return scm_panel::update(app, ScmUi::Open(path));
            }
        }
        ScmUi::CommentsFold => {
            app.files.scm.panel.comments_folded = !app.files.scm.panel.comments_folded;
        }
        ScmUi::NoteToggle => app.files.scm.panel.note_open = !app.files.scm.panel.note_open,
        ScmUi::Note(note) => app.files.scm.panel.note = note,
        ScmUi::Send(target) => send(app, target),
        ScmUi::Blame(path, sources) => app.files.scm.panel.blame = Some((path, sources)),
        _ => {}
    }
    Task::none()
}

fn store(app: &mut App, change: impl FnOnce(&mut Vec<ReviewDraft>)) {
    crate::app::prefs::change_settings(app, |settings| {
        change(&mut settings.review_drafts);
        review_drafts::keep(&mut settings.review_drafts);
    });
}

/// Saves the open comment when it has words, and drops it when it has none.
fn keep_editing(app: &mut App) {
    if app
        .files
        .scm
        .panel
        .editing
        .as_ref()
        .is_some_and(|draft| !draft.text.trim().is_empty())
    {
        save(app);
    } else {
        cancel(app);
    }
}

/// Keeps the open comment when its file or checkout is no longer the one shown.
pub fn settle(app: &mut App) {
    let left = app.files.scm.panel.editing.as_ref().is_some_and(|draft| {
        app.files.scm.selected.as_ref() != Some(&draft.path)
            || !same_folder(Some(&draft.folder), app.files.folder.as_deref())
    });
    if left {
        keep_editing(app);
    }
    reopen(app);
}

/// The comment as its box shows it: with the words that were still being typed.
fn typed_back(mut draft: ReviewDraft) -> ReviewDraft {
    if let Some(typed) = draft.typed.take() {
        draft.text = typed;
    }
    draft
}

/// Opens the box again on a half-typed comment of the file shown.
fn reopen(app: &mut App) {
    if app.files.scm.panel.editing.is_some() {
        return;
    }
    let Some(path) = app.files.scm.selected.as_ref() else {
        return;
    };
    let found = app.settings.review_drafts.iter().find(|draft| {
        draft.typed.is_some()
            && draft.status == DraftStatus::Open
            && &draft.path == path
            && same_folder(Some(&draft.folder), app.files.folder.as_deref())
    });
    app.files.scm.panel.editing = found.cloned().map(typed_back);
}

/// Saves the words in the open box beside the comments, without making them a comment.
pub fn keep_typed(app: &mut App) {
    let Some(open) = app.files.scm.panel.editing.clone() else {
        return;
    };
    if open.text.trim().is_empty() {
        cancel(app);
        return;
    }
    store(app, |drafts| {
        match drafts.iter_mut().find(|old| old.id == open.id) {
            Some(old) => old.typed = (old.text != open.text).then(|| open.text.clone()),
            None => drafts.push(ReviewDraft {
                typed: Some(open.text.clone()),
                text: String::new(),
                ..open.clone()
            }),
        }
    });
}

/// Closes the box and forgets what was typed in it; a comment never saved goes with it.
fn cancel(app: &mut App) {
    let Some(open) = app.files.scm.panel.editing.take() else {
        return;
    };
    store(app, |drafts| {
        for draft in drafts.iter_mut().filter(|draft| draft.id == open.id) {
            draft.typed = None;
        }
        drafts.retain(|draft| draft.id != open.id || !draft.text.trim().is_empty());
    });
}

fn add(app: &mut App, path: String, line: usize) {
    if app.files.scm.selected.as_deref() != Some(path.as_str()) {
        return;
    }
    keep_editing(app);
    let (Some(folder), Some(diff)) = (app.files.folder.clone(), app.files.scm.diff.as_ref()) else {
        return;
    };
    let lines: Vec<&str> = diff.current.lines().collect();
    let Some(text) = line.checked_sub(1).and_then(|at| lines.get(at)) else {
        return;
    };
    let added = added_lines(&diff.base, &diff.current);
    let created_at = now_ms();
    let draft = ReviewDraft {
        id: format!("native-{created_at}-{line}"),
        folder,
        pane_id: None,
        line,
        end_line: None,
        hash: review_drafts::line_hash(text),
        snippet: review_drafts::snippet_at(&lines, line, &added),
        text: String::new(),
        typed: None,
        status: DraftStatus::Open,
        created_at,
        sent_at: None,
        path,
    };
    app.files.scm.panel.editing = Some(draft);
}

fn save(app: &mut App) {
    let Some(mut draft) = app.files.scm.panel.editing.take() else {
        return;
    };
    draft.text = draft.text.trim().to_string();
    let saved = app
        .settings
        .review_drafts
        .iter()
        .any(|old| old.id == draft.id);
    if draft.text.is_empty() {
        // Saving nothing over a saved comment would delete it, so it is asked first.
        if saved {
            ask_delete(app, draft.id);
        }
        return;
    }
    store(app, |drafts| {
        match drafts.iter_mut().find(|old| old.id == draft.id) {
            Some(old) => *old = draft,
            None => drafts.push(draft),
        }
    });
}

fn ask_delete(app: &mut App, id: String) {
    app.files.scm.panel.pending_delete = app
        .settings
        .review_drafts
        .iter()
        .find(|draft| draft.id == id)
        .map(|draft| (id, draft.place()));
}

/// The checkout's place inside its repository, with forward slashes.
pub(super) fn prefix(root: &str, folder: &str) -> String {
    let flat = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_string();
    let root = flat(root);
    let folder = flat(folder.trim_start_matches(r"\\?\"));
    match folder.get(..root.len()) {
        Some(head)
            if head.eq_ignore_ascii_case(&root)
                && (folder.len() == root.len() || folder[root.len()..].starts_with('/')) =>
        {
            folder[root.len()..].trim_start_matches('/').to_string()
        }
        _ => String::new(),
    }
}

fn send(app: &mut App, target: Option<dawsha_core::ids::SessionId>) {
    app.files.scm.panel.menu = None;
    let Some(folder) = app.files.folder.clone() else {
        return;
    };
    let root = app.files.scm.status.as_ref().map(|status| &status.root);
    let prefix = root.map_or_else(String::new, |root| prefix(root, &folder));
    let ready = review_drafts::sendable(&app.settings.review_drafts, &folder);
    let body = review_drafts::message(&ready, &prefix, &app.files.scm.panel.note);
    if body.is_empty() {
        return;
    }
    let ids: BTreeSet<String> = ready.iter().map(|draft| draft.id.clone()).collect();
    let live = live_sessions(app);
    let session = match (target, live.as_slice()) {
        (Some(session), _) => session,
        (None, []) => {
            app.files.scm.notice = Some("Open a session to send review comments to.".to_string());
            return;
        }
        (None, [only]) => only.session,
        (None, _) => {
            app.files.scm.panel.menu = Some((ScmMenu::Send, app.cursor_position));
            return;
        }
    };
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    else {
        app.files.scm.notice = Some("That session is not open any more.".to_string());
        return;
    };
    match crate::app::pr_watch::insert_into_pane(app, index, &body) {
        Ok(name) => {
            let at = now_ms();
            store(app, |drafts| {
                for draft in drafts.iter_mut().filter(|draft| ids.contains(&draft.id)) {
                    draft.status = DraftStatus::Sent;
                    draft.sent_at = Some(at);
                }
            });
            app.files.scm.panel.note.clear();
            app.files.scm.panel.note_open = false;
            let what = match ids.len() {
                0 => "your note".to_string(),
                1 => "1 comment".to_string(),
                count => format!("{count} comments"),
            };
            app.files.scm.notice = Some(format!(
                "Added {what} to {name}. Press Enter there to send."
            ));
        }
        Err(error) => app.files.scm.notice = Some(error),
    }
}

fn open_across(app: &mut App, folder: String, path: String) -> Task<Msg> {
    if same_folder(app.files.folder.as_deref(), Some(&folder)) {
        app.files.scm.panel.all = false;
        return scm_panel::update(app, ScmUi::Open(path));
    }
    if !is_local(Path::new(&folder)) || !Path::new(&folder).is_dir() {
        app.files.scm.notice = Some("That checkout is no longer available.".to_string());
        return Task::none();
    }
    let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    app.files_choice = Some((session, folder.clone()));
    if !app.files.set_folder(Some(folder)) {
        return Task::none();
    }
    app.files.config = Default::default();
    app.files.workspaces = Default::default();
    app.files.scm.panel.all = false;
    let load = super::refresh(app);
    let mode = super::files_update(app, FilesMsg::SetMode(FilesMode::SourceControl));
    let open = scm_panel::update(app, ScmUi::Open(path));
    Task::batch([load, mode, open])
}

fn load_groups(app: &App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let sessions = sessions(app);
    let result_folder = folder.clone();
    crate::work::perform(
        async move { read_groups(&folder, &sessions) },
        move |groups| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::Groups(groups))),
    )
}

/// One group per checkout with uncommitted changes: the main checkout first, then by heading.
pub fn read_groups(folder: &str, sessions: &[ReviewSession]) -> Vec<ReviewGroup> {
    let Ok((_, checkouts)) = super::config::read_worktrees(folder) else {
        return Vec::new();
    };
    let mut groups: Vec<ReviewGroup> = checkouts
        .into_iter()
        .filter(|checkout| !checkout.unavailable)
        .filter_map(|checkout| {
            let folder = checkout.folder.trim_start_matches(r"\\?\").to_string();
            if !is_local(Path::new(&folder)) {
                return None;
            }
            let status = repo_status(&folder).ok()?;
            let mut files: Vec<ReviewFile> = status
                .info
                .files
                .iter()
                .map(|file| ReviewFile {
                    path: file.path.clone(),
                    letter: letter_code(file),
                    added: file.added,
                    removed: file.removed,
                })
                .collect();
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let canonical = PathBuf::from(&checkout.folder);
            let sessions = sessions
                .iter()
                .filter(|session| {
                    is_local(Path::new(&session.folder))
                        && std::fs::canonicalize(&session.folder)
                            .is_ok_and(|path| path == canonical)
                })
                .cloned()
                .collect();
            (!files.is_empty()).then_some(ReviewGroup {
                folder,
                main: checkout.main,
                branch: checkout.branch,
                files,
                sessions,
            })
        })
        .collect();
    groups.sort_by_key(|group| (!group.main, group.heading().to_lowercase()));
    groups
}

/// Reads the open sessions' logs for the edits they made to `path`.
pub(super) fn load_blame(app: &App, path: String) -> Task<Msg> {
    let (Some(folder), Some(homes)) = (app.files.folder.clone(), app.locations.sessions.clone())
    else {
        return Task::none();
    };
    let requests: Vec<(ReviewSession, LogRequest)> = app
        .panes
        .iter()
        .filter_map(|pane| {
            let request = crate::app::session::request_for(pane)?;
            let session = ReviewSession {
                session: pane.snapshot.session,
                title: pane.name.clone(),
                kind: pane.kind,
                folder: request.folder.clone(),
            };
            Some((session, request))
        })
        .collect();
    if requests.is_empty() {
        return Task::none();
    }
    let result_folder = folder.clone();
    let wanted = path.clone();
    crate::work::perform(
        async move {
            let root = dawsha_git::repo_root(&folder).unwrap_or(folder);
            let mut locate = dawsha_sessions::timeline::log_locator(homes);
            requests
                .into_iter()
                .filter_map(|(session, request)| {
                    let log = locate(&request)?;
                    let size = std::fs::metadata(&log).ok()?.len();
                    if size > MAX_LOG_BYTES {
                        return None;
                    }
                    let events: Vec<TimelineEvent> =
                        dawsha_timeline::session_timeline::parse_log_file(
                            request.agent,
                            &log,
                            size,
                        )
                        .ok()?
                        .into_iter()
                        .map(activity_event)
                        .collect();
                    let edits =
                        collect_edits(&events, &request.folder, &prefix(&root, &request.folder))
                            .remove(&wanted)?;
                    Some(BlameSource {
                        key: session.session.0.to_string(),
                        label: session.title,
                        agent: session.kind.agent().map(str::to_string),
                        edits,
                    })
                })
                .collect()
        },
        move |sources| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::Blame(path, sources))),
    )
}

fn activity_event(event: dawsha_timeline::timeline::TimelineEvent) -> TimelineEvent {
    let at = event.at as f64;
    match event.kind {
        TimelineKind::Prompt => TimelineEvent::Prompt {
            at,
            text: event.text,
        },
        TimelineKind::Edit => TimelineEvent::Edit {
            at,
            path: event.path.unwrap_or_default(),
            added: u32::try_from(event.added.unwrap_or(0)).unwrap_or(u32::MAX),
            removed: u32::try_from(event.removed.unwrap_or(0)).unwrap_or(u32::MAX),
        },
        _ => TimelineEvent::Other,
    }
}
