//! Notices that an agent of the same project worked after the pane's rows were read: it finished a turn, or its log
//! shows a command running. The pane then says so and waits; nothing is read again by itself.

use crate::agent_control::rules::project_for_folder;
use crate::app::App;
use dawsha_status::rules::RuleState;
use std::time::{Duration, Instant};

/// How often the sessions are looked at.
const EVERY: Duration = Duration::from_secs(1);

/// What the watch remembers between looks.
#[derive(Debug, Default)]
pub struct Watch {
    /// The document and the moment its rows were read.
    rows: Option<(u64, Instant)>,
    /// The sessions seen working since then.
    working: Vec<u64>,
    /// The last look.
    looked: Option<Instant>,
}

/// One agent session of the pane's project: its id, its name, whether it works and whether a command of its runs.
pub type Seen = (u64, String, bool, bool);

fn project<'a>(app: &'a App, folder: &str) -> Option<&'a str> {
    project_for_folder(&app.settings.recent_folders, folder)
}

fn sessions(app: &App) -> Vec<Seen> {
    let here = app.settings.folder.as_deref();
    let ours = here.and_then(|folder| project(app, folder)).or(here);
    app.panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some() && !pane.ended())
        .filter(|pane| {
            let folder = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
            let theirs = folder.and_then(|folder| project(app, folder)).or(folder);
            ours.is_none() || theirs.is_none() || same(ours, theirs)
        })
        .map(|pane| {
            let session = pane.snapshot.session;
            let running = app
                .todo_cache
                .get(&session)
                .is_some_and(|log| log.activity().1);
            let working = pane.activity == Some(RuleState::Working);
            (session.0, pane.name.clone(), working, running)
        })
        .collect()
}

fn same(a: Option<&str>, b: Option<&str>) -> bool {
    let plain = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
    a.map(plain) == b.map(plain)
}

/// Marks the rows stale when a session in `seen` ran a command or stopped working since the last look.
pub fn judge(watch: &mut Watch, rows: Option<(u64, Instant)>, seen: &[Seen]) -> Option<String> {
    if watch.rows != rows {
        watch.rows = rows;
        watch.working.clear();
        return None;
    }
    rows?;
    let mut by = None;
    for (session, name, working, running) in seen {
        let was = watch.working.contains(session);
        if *working && !was {
            watch.working.push(*session);
        }
        if *running || (was && !*working) {
            watch.working.retain(|id| id != session);
            by = by.or_else(|| Some(name.clone()));
        }
    }
    by
}

/// Looks at the sessions about once a second while the pane is open.
pub(super) fn look(app: &mut App) {
    let now = Instant::now();
    let due = app
        .db
        .pane
        .watch
        .looked
        .is_none_or(|at| now.duration_since(at) >= EVERY);
    if !due {
        return;
    }
    let rows = app
        .db
        .active_doc()
        .and_then(|doc| Some((doc.id, doc.read_at?)));
    let seen = sessions(app);
    let pane = &mut app.db.pane;
    pane.watch.looked = Some(now);
    if pane.watch.rows != rows {
        pane.stale = None;
    }
    if let Some(name) = judge(&mut pane.watch, rows, &seen) {
        pane.stale = Some(name);
    }
}
