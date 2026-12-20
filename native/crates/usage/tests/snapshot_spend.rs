use chrono::{Local, TimeZone};
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::history::{SessionCost, UsageHistory};
use dawsha_usage::parse::{HourUsage, UsageFile};
use dawsha_usage::snapshot::build_usage_snapshot;
use dawsha_usage::spend::{spend_period_key, spend_totals, SpendLimit, SpendPeriod};
use dawsha_usage::time::hour_key;
use std::collections::BTreeMap;

fn at(day: u32, hour: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, 0, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

fn now() -> i64 {
    at(9, 15)
}

fn projects() -> Vec<Project> {
    vec![
        Project {
            id: "web".into(),
            name: "acme-web".into(),
            folder: "C:/work/acme-web".into(),
        },
        Project {
            id: "api".into(),
            name: "billing-api".into(),
            folder: "C:/work/billing-api".into(),
        },
    ]
}

fn file(agent: Agent, session: &str, cwd: &str, hours: &[(i64, f64)]) -> UsageFile {
    UsageFile {
        agent,
        session_id: Some(session.into()),
        cwd: Some(cwd.into()),
        hours: hours
            .iter()
            .map(|(when, tokens)| {
                (
                    hour_key(*when),
                    HourUsage {
                        tokens: *tokens,
                        cache_read: 0.0,
                    },
                )
            })
            .collect(),
    }
}

fn history(costs: Vec<(&str, i64, f64, &str)>) -> UsageHistory {
    UsageHistory {
        limits: Vec::new(),
        costs: costs
            .into_iter()
            .map(|(id, when, usd, cwd)| {
                (
                    id.to_string(),
                    SessionCost {
                        at: when,
                        usd,
                        cwd: Some(cwd.to_string()),
                    },
                )
            })
            .collect(),
    }
}

#[test]
fn totals_a_session_across_days_and_a_project_for_today_only() {
    let files = [
        file(
            Agent::Claude,
            "s1",
            "C:/work/acme-web/src",
            &[(at(9, 9), 1000.0), (at(7, 9), 500.0)],
        ),
        file(
            Agent::Codex,
            "s2",
            "C:/work/acme-web",
            &[(at(9, 10), 300.0)],
        ),
    ];
    let snapshot = build_usage_snapshot(now(), &files, &projects(), &UsageHistory::default());
    assert_eq!(snapshot.sessions["s1"].tokens, 1500.0);
    assert_eq!(snapshot.sessions["s2"].cost_usd, None);
    let web = &snapshot.projects_today["web"];
    assert_eq!(web.tokens, 1300.0);
    assert_eq!(web.per_agent.claude.tokens, 1000.0);
    assert_eq!(web.per_agent.codex.tokens, 300.0);
    assert_eq!(web.cost_usd, None);
    assert!(!snapshot.projects_today.contains_key("api"));
}

#[test]
fn adds_claude_cost_from_the_history_and_keeps_old_costs_out_of_today() {
    let files = [file(
        Agent::Claude,
        "s1",
        "C:/work/acme-web",
        &[(at(9, 9), 1000.0)],
    )];
    let saved = history(vec![
        ("s1", at(9, 14), 1.84, "C:/work/acme-web"),
        ("s9", at(7, 14), 9.0, "C:/work/acme-web"),
        ("s8", at(9, 13), 0.5, "C:/work/billing-api"),
    ]);
    let snapshot = build_usage_snapshot(now(), &files, &projects(), &saved);
    assert_eq!(snapshot.sessions["s1"].cost_usd, Some(1.84));
    assert_eq!(snapshot.projects_today["web"].cost_usd, Some(1.84));
    assert_eq!(
        snapshot.projects_today["web"].per_agent.claude.cost_usd,
        Some(1.84)
    );
    let api = &snapshot.projects_today["api"];
    assert_eq!((api.tokens, api.cost_usd), (0.0, Some(0.5)));
    assert!(!snapshot.sessions.contains_key("s9") || snapshot.sessions["s9"].tokens == 0.0);
}

#[test]
fn leaves_out_projects_with_nothing_today() {
    let files = [file(
        Agent::Claude,
        "s1",
        "C:/work/acme-web",
        &[(at(7, 9), 1000.0)],
    )];
    let snapshot = build_usage_snapshot(now(), &files, &projects(), &UsageHistory::default());
    assert!(snapshot.projects_today.is_empty());
}

#[test]
fn spend_counts_costs_in_the_current_day_or_week_of_each_limited_project() {
    let projects = projects();
    let mut limits = BTreeMap::new();
    limits.insert(
        "web".to_string(),
        SpendLimit {
            amount_usd: 5.0,
            period: SpendPeriod::Day,
        },
    );
    limits.insert(
        "api".to_string(),
        SpendLimit {
            amount_usd: 50.0,
            period: SpendPeriod::Week,
        },
    );
    let saved = history(vec![
        ("a", at(9, 9), 1.0, "C:/work/acme-web/src"),
        ("b", at(9, 10), 2.0, "c:\\work\\ACME-web"),
        ("c", at(8, 10), 9.0, "C:/work/acme-web"),
        ("d", at(7, 10), 4.0, "C:/work/billing-api"),
        ("e", at(9, 12), 3.0, "C:/work/billing-api"),
        ("f", at(9, 20), 100.0, "C:/work/acme-web"),
        ("g", at(9, 9), 8.0, "C:/elsewhere"),
    ]);
    let totals = spend_totals(&projects, &limits, &saved.costs, now());
    assert_eq!(totals["web"], 3.0);
    assert_eq!(totals["api"], 7.0);
    assert_eq!(spend_period_key(at(9, 9), SpendPeriod::Week), "2026-10-05");
    assert_eq!(spend_period_key(at(9, 9), SpendPeriod::Day), "2026-10-09");
}
