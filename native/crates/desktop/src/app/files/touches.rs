//! Which agent sessions read or edited the files of the checkout shown, for the inspector's Activity tab
//! and the review list's "Also edited" mark.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use dawsha_timeline::timeline::{relative_path, TimelineEvent, TimelineKind};
use iced::Task;

use super::{review, scm};
use crate::app::{App, Msg};
use crate::files_ui::{FilesInspectorTab, FilesMode, FilesMsg, ScmUi};

const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;
/// How long after an edit a file still counts as in play between two sessions.
const OVERLAP_WINDOW_MS: i64 = 30 * 60_000;

/// What one session did to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touch {
    pub session: dawsha_core::ids::SessionId,
    pub title: String,
    pub edits: usize,
    pub reads: usize,
    /// When it last edited the file, in milliseconds since the epoch; zero when it only read it.
    pub last_edit: i64,
    pub live: bool,
}

/// The sessions' reads and edits, keyed by path inside the repository.
#[derive(Debug, Clone, Default)]
pub struct Touches {
    /// The shown folder's place inside its repository, empty at the root.
    pub prefix: String,
    pub files: BTreeMap<String, Vec<Touch>>,
    /// Files two or more running sessions edited lately.
    pub overlapped: BTreeSet<String>,
}

impl Touches {
    /// The sessions of one project file: running ones first, then by edits.
    pub fn of(&self, path: &str) -> &[Touch] {
        let key = if self.prefix.is_empty() {
            path.to_string()
        } else {
            format!("{}/{path}", self.prefix)
        };
        self.files.get(&key).map_or(&[], Vec::as_slice)
    }

    /// Counts one session's log; `inside` is the place of its folder in the repository.
    fn add(&mut self, who: &Touch, events: &[TimelineEvent], folder: &str, inside: &str) {
        let mut own: BTreeMap<String, Touch> = BTreeMap::new();
        for event in events {
            let edit = event.kind == TimelineKind::Edit;
            if !edit && event.kind != TimelineKind::Read {
                continue;
            }
            let paths = event
                .paths
                .clone()
                .unwrap_or_else(|| event.path.iter().cloned().collect());
            for path in paths {
                let file = relative_path(&path, folder);
                if file.starts_with('/') || file.starts_with("..") || file.contains(':') {
                    continue;
                }
                let key = if inside.is_empty() {
                    file
                } else {
                    format!("{inside}/{file}")
                };
                let touch = own.entry(key).or_insert_with(|| who.clone());
                if edit {
                    touch.edits += 1;
                    touch.last_edit = touch.last_edit.max(event.at);
                } else {
                    touch.reads += 1;
                }
            }
        }
        for (path, touch) in own {
            self.files.entry(path).or_default().push(touch);
        }
    }

    fn settle(&mut self, now: i64) {
        for (path, touches) in &mut self.files {
            touches.sort_by(|a, b| (b.live, b.edits, &a.title).cmp(&(a.live, a.edits, &b.title)));
            let busy = touches
                .iter()
                .filter(|t| t.live && t.edits > 0 && now - t.last_edit <= OVERLAP_WINDOW_MS)
                .count();
            if busy > 1 {
                self.overlapped.insert(path.clone());
            }
        }
    }
}

/// Reads the sessions' logs again, when the review list or the Activity tab is showing.
pub(super) fn load(app: &mut App) -> Task<Msg> {
    let activity =
        !app.files.inspector_hidden && app.files.inspector_tab == FilesInspectorTab::Activity;
    if !activity && app.files.mode != FilesMode::SourceControl {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let requests: Vec<_> = app
        .panes
        .iter()
        .filter_map(|pane| {
            let request = crate::app::session::request_for(pane)?;
            let who = Touch {
                session: pane.snapshot.session,
                title: pane.name.clone(),
                edits: 0,
                reads: 0,
                last_edit: 0,
                live: !pane.ended(),
            };
            Some((who, request))
        })
        .collect();
    let Some(homes) = app
        .locations
        .sessions
        .clone()
        .filter(|_| !requests.is_empty())
    else {
        app.files.scm.panel.touches = Some(Touches::default());
        return Task::none();
    };
    let result_folder = folder.clone();
    Task::perform(
        async move {
            let Some(root) = dawsha_git::repo_root(&folder) else {
                return Touches::default();
            };
            let mut touches = Touches {
                prefix: review::prefix(&root, &folder),
                ..Touches::default()
            };
            let mut locate = dawsha_sessions::timeline::log_locator(homes);
            for (who, request) in requests {
                // A session in another worktree changes its own copy of the file.
                if dawsha_git::repo_root(&request.folder).as_ref() != Some(&root) {
                    continue;
                }
                let Some(log) = locate(&request) else {
                    continue;
                };
                let Ok(size) = std::fs::metadata(&log).map(|data| data.len()) else {
                    continue;
                };
                if size > MAX_LOG_BYTES {
                    continue;
                }
                let Ok(events) =
                    dawsha_timeline::session_timeline::parse_log_file(request.agent, &log, size)
                else {
                    continue;
                };
                let inside = review::prefix(&root, &request.folder);
                touches.add(&who, &events, &request.folder, &inside);
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |age| i64::try_from(age.as_millis()).unwrap_or(i64::MAX));
            touches.settle(now);
            touches
        },
        move |touches| scm::wrap_for(result_folder, FilesMsg::Scm(ScmUi::Touched(touches))),
    )
}
