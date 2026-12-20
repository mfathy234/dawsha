//! The source of the work report: the indexed sessions of the projects since a time, as the report's work items.

use crate::index::list_session_sources;
use crate::model::{Project, ResumeQuery, SessionHomes, SessionSource};
use dawsha_recap::work_items::WorkSession;
use dawsha_recap::work_worktrees::WorkProject;

/// A source for the work report service: the indexed sessions of the given projects from a time (milliseconds) onwards.
pub fn work_sources(
    homes: SessionHomes,
) -> impl Fn(&[WorkProject], i64) -> Result<Vec<WorkSession>, String> + Send + Sync + 'static {
    move |projects, since| {
        let projects: Vec<Project> = projects
            .iter()
            .map(|p| Project {
                id: p.id.clone(),
                name: p.name.clone(),
                folder: p.folder.clone(),
            })
            .collect();
        let sources = list_session_sources(&projects, &ResumeQuery::default(), &homes, Some(since));
        Ok(sources.into_iter().map(work_session).collect())
    }
}

fn work_session(source: SessionSource) -> WorkSession {
    let session = source.session;
    WorkSession {
        agent: session.agent,
        id: session.id,
        project_id: session.project_id,
        title: session.title,
        started_at: session.started_at,
        modified_at: session.modified_at,
        last_activity_at: Some(session.last_activity_at),
        work_branch: session.work_branch,
        active_spans: session.active_spans,
        source_path: Some(source.path),
    }
}
