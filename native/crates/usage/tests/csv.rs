use chrono::{Local, TimeZone};
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::csv::{
    build_usage_csv, csv_cell, export_file_name, export_window, CsvInput, ExportCost,
    ExportGrouping, ExportRange, ExportSession,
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

fn lines(text: &str) -> Vec<&str> {
    text.trim_end_matches("\r\n").split("\r\n").collect()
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
fn ranges_cover_local_days_and_a_sunday_week_starts_the_monday_before() {
    let window = export_window(ExportRange::Today, now());
    assert_eq!(
        (window.from.as_deref(), window.to.as_deref()),
        (Some("2026-11-11"), Some("2026-11-11"))
    );
    let week = export_window(ExportRange::Week, now());
    assert_eq!(week.from.as_deref(), Some("2026-11-09"));
    let month = export_window(ExportRange::Month, now());
    assert_eq!(month.from.as_deref(), Some("2026-11-01"));
    let last = export_window(ExportRange::LastMonth, now());
    assert_eq!(
        (last.from.as_deref(), last.to.as_deref()),
        (Some("2026-10-01"), Some("2026-10-31"))
    );
    let all = export_window(ExportRange::All, now());
    assert_eq!((all.from, all.to), (None, None));
    let sunday = Local
        .with_ymd_and_hms(2026, 11, 15, 9, 0, 0)
        .earliest()
        .unwrap()
        .timestamp_millis();
    assert_eq!(
        export_window(ExportRange::Week, sunday).from.as_deref(),
        Some("2026-11-09")
    );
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
fn leaves_out_days_outside_the_range() {
    let sessions = [session(
        "s1",
        Agent::Claude,
        Some("C:/work/web-app"),
        vec![row("2026-10-30", "opus", 1.0, 1.0, 0.0, 0.0)],
    )];
    assert_eq!(
        lines(&csv(
            ExportRange::Month,
            ExportGrouping::Day,
            &sessions,
            &[],
            &projects()
        ))
        .len(),
        1
    );
    let last = csv(
        ExportRange::LastMonth,
        ExportGrouping::Day,
        &sessions,
        &[],
        &projects(),
    );
    assert!(last.contains("2026-10-30,,,opus,1,1,0,0,"));
}

#[test]
fn groups_by_day_alone_by_project_alone_and_by_session() {
    let sessions = [
        session(
            "s1",
            Agent::Claude,
            Some("C:/work/web-app"),
            vec![row("2026-11-10", "opus", 10.0, 20.0, 30.0, 40.0)],
        ),
        session(
            "s2",
            Agent::Codex,
            None,
            vec![row("2026-11-09", "", 5.0, 5.0, 0.0, 0.0)],
        ),
    ];
    let by_day = csv(
        ExportRange::Month,
        ExportGrouping::Day,
        &sessions,
        &[],
        &projects(),
    );
    assert_eq!(
        lines(&by_day)[1..3],
        ["2026-11-09,,,,5,5,0,0,", "2026-11-10,,,opus,10,20,30,40,"]
    );
    let by_project = csv(
        ExportRange::Month,
        ExportGrouping::Project,
        &sessions,
        &[],
        &projects(),
    );
    assert_eq!(
        lines(&by_project)[1..3],
        [",Other,,,5,5,0,0,", ",web-app,,opus,10,20,30,40,"]
    );
    let by_session = csv(
        ExportRange::Month,
        ExportGrouping::Session,
        &sessions,
        &[],
        &projects(),
    );
    assert_eq!(
        lines(&by_session)[1..3],
        [
            "2026-11-09,Other,Codex,,5,5,0,0,",
            "2026-11-10,web-app,Claude,opus,10,20,30,40,"
        ]
    );
}

#[test]
fn adds_reported_cost_to_its_day_project_and_agent_rounded_to_four_places() {
    let sessions = [session(
        "s1",
        Agent::Claude,
        Some("C:/work/web-app"),
        vec![row("2026-11-10", "opus", 10.0, 20.0, 30.0, 40.0)],
    )];
    let costs = [ExportCost {
        day: "2026-11-10".into(),
        session_key: "s1".into(),
        cwd: Some("C:/work/web-app".into()),
        usd: 1.23456,
    }];
    let text = csv(
        ExportRange::Month,
        ExportGrouping::DayProjectAgent,
        &sessions,
        &costs,
        &projects(),
    );
    assert!(text.contains("2026-11-10,web-app,Claude,opus,10,20,30,40,1.2346"));
}

#[test]
fn keeps_cost_that_has_no_token_rows() {
    let costs = [ExportCost {
        day: "2026-11-10".into(),
        session_key: "gone".into(),
        cwd: None,
        usd: 2.0,
    }];
    let text = csv(
        ExportRange::Month,
        ExportGrouping::Day,
        &[],
        &costs,
        &projects(),
    );
    assert!(text.contains("2026-11-10,,,,0,0,0,0,2"));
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

#[test]
fn an_empty_export_is_only_the_header() {
    let text = csv(ExportRange::All, ExportGrouping::Day, &[], &[], &[]);
    assert_eq!(
        text,
        "date,project,agent,model,input,output,cache read,cache write,cost\r\n"
    );
}

#[test]
fn names_the_file_by_its_range_and_day() {
    assert_eq!(
        export_file_name(ExportRange::LastMonth, now()),
        "dawsha-usage-last-month-2026-11-11.csv"
    );
    assert_eq!(
        export_file_name(ExportRange::All, now()),
        "dawsha-usage-all-2026-11-11.csv"
    );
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

#[test]
fn turns_codex_running_totals_into_amounts_with_the_model_from_the_turn() {
    let when = Local
        .with_ymd_and_hms(2026, 11, 10, 9, 0, 0)
        .unwrap()
        .to_rfc3339();
    let total = |input: f64, cached: f64, output: f64| {
        serde_json::json!({ "type": "event_msg", "timestamp": when, "payload": { "type": "token_count", "info": { "total_token_usage": { "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output } } } })
            .to_string()
    };
    let input = [
        serde_json::json!({ "type": "session_meta", "timestamp": when, "payload": { "id": "x1", "cwd": "C:/x" } }).to_string(),
        serde_json::json!({ "type": "turn_context", "payload": { "model": "gpt-5" } }).to_string(),
        total(100.0, 40.0, 10.0),
        total(150.0, 60.0, 25.0),
    ];
    let done = run_detail(Agent::Codex, &input);
    assert_eq!(
        done.rows,
        vec![row("2026-11-10", "gpt-5", 90.0, 25.0, 60.0, 0.0)]
    );
}
