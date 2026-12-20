//! Ported from tests/unit/workDashboard.test.ts: how sessions group into tickets, and what a ticket is typed as.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{WorkItem, WorkType};
use dawsha_recap::work_tickets::work_tickets;

fn at(day: u32, hour: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, 0, 0)
        .earliest()
        .expect("a local time that exists")
        .timestamp_millis()
}

fn item(id: &str) -> WorkItem {
    WorkItem {
        id: id.to_string(),
        title: id.to_string(),
        project_id: "a".to_string(),
        project: "Alpha".to_string(),
        worktree: None,
        kind: WorkType::Feature,
        agent: Agent::Claude,
        branch: None,
        ticket: None,
        started_at: at(16, 10),
        ended_at: at(16, 11),
        spans: None,
    }
}

#[test]
fn sessions_on_one_branch_of_one_project_are_one_ticket() {
    let s1 = WorkItem {
        branch: Some("fix/18550".into()),
        ticket: Some("#18550".into()),
        kind: WorkType::Conversation,
        title: "Look at login".into(),
        started_at: at(16, 8),
        ended_at: at(16, 9),
        ..item("s1")
    };
    let s2 = WorkItem {
        branch: Some("fix/18550".into()),
        ticket: Some("#18550".into()),
        kind: WorkType::Bug,
        title: "Fix login".into(),
        ..item("s2")
    };
    let s3 = WorkItem {
        branch: Some("feature/26412-stock".into()),
        ticket: Some("#26412".into()),
        kind: WorkType::Feature,
        ..item("s3")
    };
    let s4 = WorkItem {
        branch: Some("feature/26412-stock".into()),
        ticket: Some("#26412".into()),
        project_id: "b".into(),
        project: "Beta".into(),
        ..item("s4")
    };
    let s5 = WorkItem {
        branch: Some("main".into()),
        kind: WorkType::Conversation,
        ..item("s5")
    };
    let s6 = WorkItem {
        branch: Some("main".into()),
        kind: WorkType::Bug,
        title: "Hotfix on main".into(),
        ..item("s6")
    };
    let s7 = WorkItem {
        branch: None,
        kind: WorkType::Conversation,
        ..item("s7")
    };
    let tickets = work_tickets(&[s1, s2, s3, s4, s5, s6, s7], 0, at(17, 0));
    let summary: Vec<(String, Option<String>, WorkType, Vec<String>)> = tickets
        .iter()
        .map(|ticket| {
            (
                ticket.project.clone(),
                ticket.ticket.clone(),
                ticket.kind,
                ticket.items.iter().map(|item| item.id.clone()).collect(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                "Alpha".into(),
                Some("#18550".into()),
                WorkType::Bug,
                vec!["s2".into(), "s1".into()]
            ),
            (
                "Alpha".into(),
                Some("#26412".into()),
                WorkType::Feature,
                vec!["s3".into()]
            ),
            (
                "Beta".into(),
                Some("#26412".into()),
                WorkType::Feature,
                vec!["s4".into()]
            ),
            ("Alpha".into(), None, WorkType::Bug, vec!["s6".into()]),
        ]
    );
    let fix = tickets
        .iter()
        .find(|ticket| ticket.ticket.as_deref() == Some("#18550"))
        .expect("the fix ticket");
    assert_eq!(fix.title, "Look at login");
    assert_eq!(fix.active_ms, 2 * 3_600_000);
}

#[test]
fn a_ticket_whose_sessions_only_talked_takes_its_type_from_the_branch() {
    let feature = WorkItem {
        branch: Some("feature/x".into()),
        kind: WorkType::Conversation,
        ..item("s1")
    };
    let spike = WorkItem {
        branch: Some("spike/x".into()),
        kind: WorkType::Conversation,
        ..item("s1")
    };
    assert_eq!(
        work_tickets(&[feature], 0, at(17, 0))[0].kind,
        WorkType::Feature
    );
    assert_eq!(
        work_tickets(&[spike], 0, at(17, 0))[0].kind,
        WorkType::Other
    );
}
