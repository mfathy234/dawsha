use chrono::{Local, TimeZone};
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::csv::{
    build_usage_csv, csv_cell, CsvInput, ExportCost, ExportGrouping, ExportRange, ExportSession,
};
use dawsha_usage::detail::{DetailParser, SessionDetail, UsageDetail};

fn now() -> i64 {
    Local
        .with_ymd_and_hms(2026, 11, 11, 12, 0, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

fn projects() -> Vec<Project> {
    vec![Project {
        id: "web".into(),
        name: "web-app".into(),
        folder: "C:/work/web-app".into(),
    }]
}

fn row(
    day: &str,
    model: &str,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
) -> UsageDetail {
    UsageDetail {
        day: day.into(),
        model: model.into(),
        input,
        output,
        cache_read,
        cache_write,
    }
}

fn session(key: &str, agent: Agent, cwd: Option<&str>, rows: Vec<UsageDetail>) -> ExportSession {
    ExportSession {
        key: key.into(),
        detail: SessionDetail {
            agent,
            session_id: Some(key.into()),
            cwd: cwd.map(str::to_string),
            rows,
        },
    }
}

fn csv(
    range: ExportRange,
    grouping: ExportGrouping,
    sessions: &[ExportSession],
    costs: &[ExportCost],
    projects: &[Project],
) -> String {
    build_usage_csv(&CsvInput {
        now: now(),
        range,
        grouping,
        projects,
        sessions,
        costs,
    })
}

#[test]
fn quotes_commas_quotes_and_line_breaks_and_guards_formulas() {
    assert_eq!(csv_cell("a,b"), "\"a,b\"");
    assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_cell("two\nlines"), "\"two\nlines\"");
    assert_eq!(csv_cell("plain"), "plain");
    for start in ["=1+1", "+1", "-1", "@SUM(A1)"] {
        assert_eq!(csv_cell(start), format!("'{start}"));
    }
    assert_eq!(
        csv_cell("=HYPERLINK(\"x\",\"y\")"),
        "\"'=HYPERLINK(\"\"x\"\",\"\"y\"\")\""
    );
    assert_eq!(csv_cell("مشروع, ثنائي"), "\"مشروع, ثنائي\"");
    assert_eq!(csv_cell(""), "");
}

#[test]
fn writes_the_header_and_one_row_per_day_project_and_agent() {
    let sessions = [
        session(
            "s1",
            Agent::Claude,
            Some("C:/work/web-app"),
            vec![row("2026-11-10", "opus", 10.0, 20.0, 30.0, 40.0)],
        ),
        session(
            "s2",
            Agent::Claude,
            Some("C:/work/web-app"),
            vec![row("2026-11-10", "sonnet", 1.0, 2.0, 3.0, 4.0)],
        ),
    ];
    let text = csv(
        ExportRange::Month,
        ExportGrouping::DayProjectAgent,
        &sessions,
        &[],
        &projects(),
    );
    assert_eq!(text, "date,project,agent,model,input,output,cache read,cache write,cost\r\n2026-11-10,web-app,Claude,opus; sonnet,11,22,33,44,\r\n");
}

#[test]
fn guards_project_names_that_start_like_a_formula() {
    let named = vec![Project {
        id: "web".into(),
        name: "=cmd".into(),
        folder: "C:/work/web-app".into(),
    }];
    let sessions = [session(
        "s1",
        Agent::Claude,
        Some("C:/work/web-app"),
        vec![row("2026-11-10", "opus", 1.0, 1.0, 0.0, 0.0)],
    )];
    let text = csv(
        ExportRange::Month,
        ExportGrouping::Project,
        &sessions,
        &[],
        &named,
    );
    assert!(text.contains(",'=cmd,"));
}

fn run_detail(agent: Agent, input: &[String]) -> SessionDetail {
    let mut parser = DetailParser::for_agent(agent).unwrap();
    for line in input {
        parser.push(line);
    }
    parser.finish()
}

#[test]
fn splits_claude_usage_and_counts_a_repeated_message_once() {
    let when = Local
        .with_ymd_and_hms(2026, 11, 10, 9, 0, 0)
        .unwrap()
        .to_rfc3339();
    let usage = serde_json::json!({ "input_tokens": 10, "output_tokens": 20, "cache_creation_input_tokens": 30, "cache_read_input_tokens": 40 });
    let record = serde_json::json!({ "type": "assistant", "timestamp": when, "cwd": "C:/x", "sessionId": "c1", "message": { "id": "m1", "model": "claude-opus", "usage": usage } });
    let done = run_detail(Agent::Claude, &[record.to_string(), record.to_string()]);
    assert_eq!(done.session_id.as_deref(), Some("c1"));
    assert_eq!(
        done.rows,
        vec![row("2026-11-10", "claude-opus", 10.0, 20.0, 40.0, 30.0)]
    );
}
