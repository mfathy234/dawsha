//! A while after start: one notice for the first project with more than three leftover worktrees.

use super::{App, Msg};
use dawsha_core::local_path::is_local;
use dawsha_workspace::{count_cleanup, should_offer_cleanup};
use iced::Task;
use std::path::Path;
use std::time::{Duration, Instant};

const DELAY: Duration = Duration::from_secs(8);

/// Where the nudge stands.
#[derive(Debug, Default)]
pub struct Nudge {
    due: Option<Instant>,
    asked: bool,
    /// The project offered now: its id, name and count.
    pub offer: Option<(String, String, usize)>,
}

#[derive(Debug, Clone)]
pub enum NudgeMsg {
    Counted(Vec<(String, String, usize)>),
    CleanUp,
    Dismiss,
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.nudge.asked {
        return Task::none();
    }
    let due = *app.nudge.due.get_or_insert(now + DELAY);
    if now < due || !app.orchestrator.settled(app.settings.orchestrator.enabled) {
        return Task::none();
    }
    app.nudge.asked = true;
    // A session's own worktree counts as its project, which is asked about first.
    let (worktrees, own): (Vec<_>, Vec<_>) = super::sidebar::projects(app)
        .into_iter()
        .partition(|p| dawsha_workspace::is_own_worktree(&p.folder));
    let projects: Vec<(String, String, String)> = own
        .into_iter()
        .chain(
            worktrees
                .into_iter()
                .map(|p| crate::frame::project::Project {
                    name: p.name.trim_end_matches(" · worktree").to_string(),
                    ..p
                }),
        )
        .filter(|p| !p.folder.is_empty() && is_local(Path::new(&p.folder)))
        .map(|p| (p.id, p.name, p.folder))
        .collect();
    if projects.is_empty() {
        return Task::none();
    }
    let open: Vec<String> = app
        .panes
        .iter()
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .chain(app.orchestrator.folders())
        .collect();
    crate::work::perform(
        async move {
            projects
                .into_iter()
                .map(|(id, name, folder)| (id, name, count_cleanup(&folder, &open)))
                .collect()
        },
        |counted| Msg::Nudge(NudgeMsg::Counted(counted)),
    )
}

pub(super) fn update(app: &mut App, message: NudgeMsg) -> Task<Msg> {
    match message {
        NudgeMsg::Counted(counted) => {
            let found = counted.into_iter().find(|(id, _, count)| {
                let last = app.settings.cleanup_offered.get(id).copied().unwrap_or(0);
                should_offer_cleanup(*count, usize::try_from(last).unwrap_or(usize::MAX))
            });
            if let Some((id, name, count)) = found {
                let kept = (id.clone(), count as u64);
                super::change_settings(app, |s| {
                    s.cleanup_offered.insert(kept.0, kept.1);
                });
                app.nudge.offer = Some((id, name, count));
            }
        }
        NudgeMsg::CleanUp => {
            if let Some((id, _, _)) = app.nudge.offer.take() {
                let clean = super::project_care::ProjectMsg::Cleanup(id);
                return super::project_care::update(app, clean);
            }
        }
        NudgeMsg::Dismiss => app.nudge.offer = None,
    }
    Task::none()
}
