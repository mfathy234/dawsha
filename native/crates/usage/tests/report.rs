use chrono::{Local, TimeZone};
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::history::{LimitReading, SessionCost, UsageHistory};
use dawsha_usage::parse::{HourUsage, UsageFile};
use dawsha_usage::report::{build_usage_report, ReportInput, UsageSource};
use dawsha_usage::time::hour_key;
use dawsha_usage::window::{range_window, RangeWindow, UsageRange};
use std::collections::BTreeMap;

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

const NOW_DAY: u32 = 8;

fn now() -> i64 {
    at(NOW_DAY, 18, 0)
}

fn projects() -> Vec<Project> {
    vec![
        Project {
            id: "acme".into(),
            name: "acme-web".into(),
            folder: "C:\\work\\acme-web".into(),
        },
        Project {
            id: "billing".into(),
            name: "billing-api".into(),
            folder: "C:\\work\\billing-api".into(),
        },
    ]
}

fn file(agent: Agent, cwd: Option<&str>, hours: Vec<(i64, f64, f64)>, session: &str) -> UsageFile {
    let mut map = BTreeMap::new();
    for (when, tokens, cache_read) in hours {
        map.insert(hour_key(when), HourUsage { tokens, cache_read });
    }
    UsageFile {
        agent,
        session_id: Some(session.into()),
        cwd: cwd.map(str::to_string),
        hours: map,
    }
}

fn sources() -> Vec<UsageSource> {
    vec![
        UsageSource {
            agent: Agent::Claude,
            found: true,
            files: 1,
        },
        UsageSource {
            agent: Agent::Codex,
            found: true,
            files: 1,
        },
    ]
}

fn fixture_files() -> Vec<UsageFile> {
    vec![
        file(
            Agent::Claude,
            Some("C:\\work\\acme-web"),
            vec![(at(8, 9, 0), 1000.0, 9000.0), (at(7, 10, 0), 500.0, 0.0)],
            "s-claude",
        ),
        file(
            Agent::Codex,
            Some("C:\\work\\acme-web"),
            vec![(at(8, 11, 0), 300.0, 50.0)],
            "c1",
        ),
        file(
            Agent::Codex,
            Some("C:\\work\\billing-api"),
            vec![(at(5, 11, 0), 700.0, 0.0)],
            "c2",
        ),
        file(
            Agent::Claude,
            Some("D:\\unlisted"),
            vec![(at(8, 12, 0), 40.0, 0.0)],
            "c3",
        ),
        file(
            Agent::Claude,
            Some("C:\\work\\acme-web"),
            vec![(at(1, 12, 0), 9999.0, 0.0)],
            "old",
        ),
    ]
}

fn fixture_history() -> UsageHistory {
    let mut windows_a = BTreeMap::new();
    windows_a.insert("five_hour".to_string(), 20.0);
    windows_a.insert("seven_day".to_string(), 10.0);
    windows_a.insert("seven_day_fable".to_string(), 5.0);
    let mut windows_b = BTreeMap::new();
    windows_b.insert("five_hour".to_string(), 62.0);
    windows_b.insert("seven_day".to_string(), 18.0);
    let mut windows_c = BTreeMap::new();
    windows_c.insert("five_hour".to_string(), 99.0);
    let mut costs = BTreeMap::new();
    costs.insert(
        "s1".to_string(),
        SessionCost {
            at: at(8, 17, 0),
            usd: 4.25,
            cwd: Some("C:\\work\\acme-web".into()),
        },
    );
    costs.insert(
        "s2".to_string(),
        SessionCost {
            at: at(7, 12, 0),
            usd: 1.5,
            cwd: Some("D:\\unlisted".into()),
        },
    );
    costs.insert(
        "old".to_string(),
        SessionCost {
            at: at(1, 12, 0),
            usd: 50.0,
            cwd: Some("C:\\work\\acme-web".into()),
        },
    );
    UsageHistory {
        limits: vec![
            LimitReading {
                at: at(8, 8, 0),
                windows: windows_a,
                resets: None,
            },
            LimitReading {
                at: at(8, 17, 0),
                windows: windows_b,
                resets: None,
            },
            LimitReading {
                at: at(1, 8, 0),
                windows: windows_c,
                resets: None,
            },
        ],
        costs,
    }
}

fn report(range: UsageRange) -> dawsha_usage::report::UsageReport {
    let files = fixture_files();
    let projects = projects();
    let history = fixture_history();
    build_usage_report(&ReportInput {
        range,
        now: now(),
        files: &files,
        projects: &projects,
        history: &history,
        sources: sources(),
    })
}

#[test]
fn day_ranges_list_the_local_days_and_today_lists_24_hours() {
    let today: RangeWindow = range_window(UsageRange::Today, now());
    assert!(today.hourly);
    assert_eq!(today.keys.len(), 24);
    assert_eq!(today.keys[0], hour_key(at(8, 0, 0)));
    assert_eq!(today.start, at(8, 0, 0));
    let week = range_window(UsageRange::Days7, now());
    assert_eq!(
        week.keys,
        [
            "2026-10-02",
            "2026-10-03",
            "2026-10-04",
            "2026-10-05",
            "2026-10-06",
            "2026-10-07",
            "2026-10-08"
        ]
    );
    assert_eq!(week.start, at(2, 0, 0));
    assert_eq!(range_window(UsageRange::Days30, now()).keys.len(), 30);
    assert_eq!(
        range_window(UsageRange::Days30, now()).keys[29],
        "2026-10-08"
    );
}

#[test]
fn ranges_are_parsed_by_their_ids() {
    assert_eq!(UsageRange::parse("7d"), Some(UsageRange::Days7));
    assert_eq!(UsageRange::parse("year"), None);
}

#[test]
fn sums_tokens_per_day_and_agent_and_leaves_cost_empty_for_agents_without_cost_data() {
    let week = report(UsageRange::Days7);
    let today = week
        .buckets
        .iter()
        .find(|bucket| bucket.key == "2026-10-08")
        .unwrap();
    assert_eq!(today.per_agent.claude.tokens, 1040.0);
    assert_eq!(today.per_agent.claude.cost_usd, Some(4.25));
    assert_eq!(today.per_agent.codex.tokens, 300.0);
    assert_eq!(today.per_agent.codex.cost_usd, None);
    let seventh = week
        .buckets
        .iter()
        .find(|bucket| bucket.key == "2026-10-07")
        .unwrap();
    assert_eq!(
        (
            seventh.per_agent.claude.tokens,
            seventh.per_agent.claude.cost_usd
        ),
        (500.0, Some(1.5))
    );
    assert!(week.has_cost);
    assert!(week.has_tokens);
}

#[test]
fn today_uses_hourly_buckets_and_leaves_other_days_out() {
    let today = report(UsageRange::Today);
    assert!(today.hourly);
    assert_eq!(today.buckets.len(), 24);
    assert_eq!(today.buckets[9].per_agent.claude.tokens, 1000.0);
    assert_eq!(today.buckets[11].per_agent.codex.tokens, 300.0);
    let claude_total: f64 = today
        .buckets
        .iter()
        .map(|bucket| bucket.per_agent.claude.tokens)
        .sum();
    assert_eq!(claude_total, 1040.0);
}

#[test]
fn groups_by_project_with_sessions_tokens_cost_and_the_busiest_agent() {
    let rows = report(UsageRange::Days7).by_project;
    let names: Vec<&str> = rows.iter().map(|row| row.project.as_str()).collect();
    assert_eq!(names, ["acme-web", "billing-api", "Other"]);
    assert_eq!(
        (
            rows[0].sessions,
            rows[0].tokens,
            rows[0].cost_usd,
            rows[0].top_agent
        ),
        (2, 1800.0, Some(4.25), Some(Agent::Claude))
    );
    assert_eq!(
        (
            rows[1].sessions,
            rows[1].tokens,
            rows[1].cost_usd,
            rows[1].top_agent
        ),
        (1, 700.0, None, Some(Agent::Codex))
    );
    assert_eq!(
        (
            rows[2].project_id.clone(),
            rows[2].tokens,
            rows[2].cost_usd,
            rows[2].top_agent
        ),
        (None, 40.0, Some(1.5), Some(Agent::Claude))
    );
}

#[test]
fn totals_each_agent_including_cache_reads_and_counts_files_with_any_use() {
    let rows = report(UsageRange::Days7).by_agent;
    let agents: Vec<Agent> = rows.iter().map(|row| row.agent).collect();
    assert_eq!(agents, [Agent::Claude, Agent::Codex, Agent::Agy]);
    assert_eq!(
        (
            rows[0].tokens,
            rows[0].cache_read,
            rows[0].sessions,
            rows[0].cost_usd
        ),
        (1540.0, 9000.0, 2, Some(5.75))
    );
    assert_eq!(
        (
            rows[1].tokens,
            rows[1].cache_read,
            rows[1].sessions,
            rows[1].cost_usd
        ),
        (1000.0, 50.0, 2, None)
    );
}

#[test]
fn a_wider_range_takes_in_older_usage_and_cost() {
    let month = report(UsageRange::Days30);
    assert_eq!(month.by_agent[0].tokens, 1540.0 + 9999.0);
    assert_eq!(month.by_agent[0].cost_usd, Some(55.75));
}

#[test]
fn keeps_the_five_hour_and_weekly_limit_readings_of_the_range_oldest_first() {
    let limits = report(UsageRange::Days7).limits;
    let keys: Vec<&str> = limits.iter().map(|series| series.key.as_str()).collect();
    assert_eq!(keys, ["five_hour", "seven_day"]);
    let points: Vec<(i64, f64)> = limits[0]
        .points
        .iter()
        .map(|point| (point.at, point.percent))
        .collect();
    assert_eq!(points, [(at(8, 8, 0), 20.0), (at(8, 17, 0), 62.0)]);
    assert_eq!(limits[1].label, "Weekly limit");
    assert_eq!(report(UsageRange::Days30).limits[0].points.len(), 3);
}

#[test]
fn an_empty_history_reports_no_data_and_no_cost() {
    let projects = projects();
    let history = UsageHistory::default();
    let empty = build_usage_report(&ReportInput {
        range: UsageRange::Days7,
        now: now(),
        files: &[],
        projects: &projects,
        history: &history,
        sources: sources(),
    });
    assert!(!empty.has_tokens);
    assert!(!empty.has_cost);
    assert!(empty.by_project.is_empty());
    assert!(empty.limits.is_empty());
    assert_eq!(empty.sources, sources());
}

#[test]
fn a_file_with_a_project_folder_that_is_not_listed_lands_in_other() {
    let files = [file(Agent::Agy, None, vec![(at(8, 9, 0), 5.0, 0.0)], "x")];
    let projects = projects();
    let history = UsageHistory::default();
    let report = build_usage_report(&ReportInput {
        range: UsageRange::Today,
        now: now(),
        files: &files,
        projects: &projects,
        history: &history,
        sources: Vec::new(),
    });
    assert_eq!(report.by_project[0].project, "Other");
    assert_eq!(report.by_project[0].top_agent, Some(Agent::Agy));
}
