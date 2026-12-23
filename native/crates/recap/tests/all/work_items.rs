//! Ported from tests/unit/workCollector.test.ts (sessionWorkItems) and tests/unit/worktreeGroups.test.ts (sessionWorkItems grouping).

use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{WorkItem, WorkType};
use dawsha_recap::work_items::{session_work_items, WorkSession};
use dawsha_recap::work_worktrees::WorkProject;

fn session(id: &str, project_id: &str, branch: Option<&str>) -> WorkSession {
    WorkSession {
        agent: Agent::Claude,
        id: id.to_string(),
        project_id: project_id.to_string(),
        title: "Stock service".to_string(),
        started_at: 1000,
        modified_at: 9000,
        last_activity_at: Some(2000),
        work_branch: branch.map(str::to_string),
        active_spans: None,
        source_path: None,
    }
}

fn project(id: &str, name: &str, folder: &str) -> WorkProject {
    WorkProject {
        id: id.to_string(),
        name: name.to_string(),
        folder: folder.to_string(),
    }
}

fn fix_commit(_: &str, _: Option<&str>, _: i64, _: i64) -> Vec<String> {
    vec!["fix: crash".to_string()]
}

#[test]
fn classifies_indexed_sessions_and_drops_duplicates() {
    let projects = vec![project("p", "Project", "C:/project")];
    let sessions = [
        session("s", "p", Some("feature/26412-stock")),
        session("s", "p", Some("feature/26412-stock")),
    ];
    let items = session_work_items(&sessions, &projects, fix_commit, |_| None);
    assert_eq!(items.len(), 1);
    let item: &WorkItem = &items[0];
    assert_eq!(item.kind, WorkType::Bug);
    assert_eq!(item.branch.as_deref(), Some("feature/26412-stock"));
    assert_eq!(item.ticket.as_deref(), Some("#26412"));
    assert_eq!((item.started_at, item.ended_at), (1000, 2000));
}
