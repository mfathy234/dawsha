//! What each session started with: noted when it is launched, and tied to its pane once that shows.

use super::App;
use crate::knowledge_work::View;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use std::time::{Duration, Instant};

/// Launches kept at most while their panes have not shown.
const LAUNCHES_MAX: usize = 32;
/// How long a session counts as just started.
const FRESH: Duration = Duration::from_secs(600);

/// What one launch gave its session.
#[derive(Debug, Clone)]
pub struct Launch {
    kind: Kind,
    folder: String,
    ids: Vec<i64>,
}

/// The facts a session started with, and when its pane showed.
#[derive(Debug, Clone)]
pub struct Started {
    pub ids: Vec<i64>,
    pub at: Instant,
}

impl Started {
    /// Whether the session started a short while ago.
    pub fn fresh(&self) -> bool {
        self.at.elapsed() < FRESH
    }
}

fn same(a: &str, b: &str) -> bool {
    crate::recent::same(a, b)
}

/// The facts a session of `kind` gets in `cwd` now; None while the start texts are not read yet.
fn given(app: &App, kind: Kind, cwd: &str) -> Option<Vec<i64>> {
    let starts = app.knowledge.starts.as_ref()?;
    if !app.settings.knowledge.for_agent(kind) {
        return Some(Vec::new());
    }
    let projects = &app.settings.recent_folders;
    let project = crate::agent_control::rules::project_for_folder(projects, cwd).unwrap_or(cwd);
    let key = app.knowledge.key_of(project);
    Some(starts.get(&key).cloned().unwrap_or_default())
}

/// A session is being launched: what it is given is noted for its pane.
pub fn launching(app: &mut App, kind: Kind, cwd: &str) {
    let Some(ids) = given(app, kind, cwd) else {
        return;
    };
    let held = &mut app.knowledge.launching;
    if held.len() >= LAUNCHES_MAX {
        held.remove(0);
    }
    held.push(Launch {
        kind,
        folder: cwd.to_owned(),
        ids,
    });
}

/// Ties each new pane to the oldest launch of its kind and folder. A pane no launch is known for started with nothing
/// we can name.
pub fn record(app: &mut App) {
    let fresh: Vec<(u64, Kind, String)> = app
        .panes
        .iter()
        .filter(|pane| !app.knowledge.started.contains_key(&pane.snapshot.session.0))
        .filter_map(|pane| {
            let launch = pane.launch.as_ref()?;
            Some((pane.snapshot.session.0, pane.kind, launch.cwd.clone()))
        })
        .collect();
    for (session, kind, cwd) in fresh {
        let held = &mut app.knowledge.launching;
        let found = held
            .iter()
            .position(|launch| launch.kind == kind && same(&launch.folder, &cwd));
        let ids = found.map(|at| held.remove(at).ids).unwrap_or_default();
        let started = Started {
            ids,
            at: Instant::now(),
        };
        app.knowledge.started.insert(session, started);
    }
}

/// A project's start text was written again: what its next launches give follows the view.
pub(super) fn written(app: &mut App, view: &View) {
    let Some(starts) = &mut app.knowledge.starts else {
        return;
    };
    let ids = view
        .rows
        .iter()
        .filter(|row| row.at_start)
        .map(|row| row.fact.id)
        .collect();
    starts.insert(view.key.clone(), ids);
}

/// What a session started with; None when it got nothing.
pub fn started(app: &App, session: SessionId) -> Option<&Started> {
    app.knowledge
        .started
        .get(&session.0)
        .filter(|started| !started.ids.is_empty())
}
