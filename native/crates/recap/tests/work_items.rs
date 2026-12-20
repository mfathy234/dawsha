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

fn base_projects() -> Vec<WorkProject> {
    vec![
        project("dawsha", "Dawsha", "C:/work/dawsha"),
        project("wt", "dawsha-wt-180-design", "C:/work/dawsha-wt-180-design"),
        project("other", "Other", "C:/work/other"),
    ]
}

fn main_of(folder: &str) -> Option<String> {
    if folder.to_lowercase().starts_with("c:/work/dawsha") {
        return Some("C:/work/dawsha".to_string());
    }
    (folder == "C:/work/other").then(|| "C:/work/other".to_string())
}

fn no_commits(_: &str, _: Option<&str>, _: i64, _: i64) -> Vec<String> {
    Vec::new()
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

#[test]
fn counts_a_worktree_session_under_its_main_project_and_shows_the_worktree_on_the_item() {
    let sessions = [
        session("a", "wt", Some("fix/18550")),
        session("b", "dawsha", Some("main")),
    ];
    let items = session_work_items(&sessions, &base_projects(), no_commits, main_of);
    let rows: Vec<(String, String, Option<String>, Option<String>)> = items
        .iter()
        .map(|item| {
            (
                item.project_id.clone(),
                item.project.clone(),
                item.worktree.clone(),
                item.branch.clone(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "dawsha".to_string(),
                "Dawsha".to_string(),
                Some("dawsha-wt-180-design".to_string()),
                Some("fix/18550".to_string()),
            ),
            (
                "dawsha".to_string(),
                "Dawsha".to_string(),
                None,
                Some("main".to_string())
            ),
        ]
    );
}

#[test]
fn leaves_a_project_without_a_known_main_checkout_as_its_own_project() {
    let sessions = [session("c", "other", None)];
    let items = session_work_items(&sessions, &base_projects(), no_commits, main_of);
    assert_eq!(items[0].project_id, "other");
    assert_eq!(items[0].project, "Other");
    assert_eq!(items[0].worktree, None);
}

#[test]
fn skips_sessions_of_projects_that_are_not_configured() {
    let sessions = [session("d", "removed", Some("main"))];
    assert!(session_work_items(&sessions, &base_projects(), no_commits, main_of).is_empty());
}
