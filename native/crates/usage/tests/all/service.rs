use chrono::Local;
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::scan::Homes;
use dawsha_usage::service::{ExportRequest, UsageService};
use dawsha_usage::window::UsageRange;
use std::fs::{self};
use std::path::PathBuf;

const CLAUDE_ID: &str = "11111111-2222-4333-8444-555555555555";
const CODEX_ID: &str = "019aaaaa-0000-7000-8000-0000000000aa";
const AGY_ID: &str = "33333333-4444-4555-8666-777777777777";

struct Fixture {
    root: PathBuf,
    homes: Homes,
    projects: Vec<Project>,
}

fn scratch(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("dawsha-usage-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let homes = Homes {
        claude: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let projects = vec![
        Project {
            id: "acme".into(),
            name: "acme-web".into(),
            folder: "C:\\work\\acme-web".into(),
        },
        Project {
            id: "docs".into(),
            name: "docs-site".into(),
            folder: "C:\\work\\docs-site".into(),
        },
    ];
    Fixture {
        root,
        homes,
        projects,
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn lines(records: &[serde_json::Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn now_iso() -> String {
    Local::now().to_rfc3339()
}

fn write_claude(fixture: &Fixture, usage: serde_json::Value) -> PathBuf {
    let dir = fixture
        .homes
        .claude
        .join("projects")
        .join("C--work-acme-web");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{CLAUDE_ID}.jsonl"));
    let text = lines(&[
        serde_json::json!({ "type": "user", "timestamp": now_iso(), "message": { "content": "hi" } }),
        serde_json::json!({ "type": "assistant", "timestamp": now_iso(), "cwd": "C:\\work\\acme-web", "sessionId": CLAUDE_ID, "message": { "id": "m1", "usage": usage } }),
    ]);
    fs::write(&path, text).unwrap();
    path
}

fn write_codex(fixture: &Fixture) {
    let dir = fixture
        .homes
        .codex
        .join("sessions")
        .join("2026")
        .join("10")
        .join("08");
    fs::create_dir_all(&dir).unwrap();
    let stamp = now_iso();
    let text = lines(&[
        serde_json::json!({ "type": "session_meta", "timestamp": stamp, "payload": { "id": CODEX_ID, "cwd": "C:\\work\\acme-web" } }),
        serde_json::json!({
            "type": "event_msg",
            "timestamp": stamp,
            "payload": { "type": "token_count", "info": { "total_token_usage": { "input_tokens": 5000, "cached_input_tokens": 4000, "output_tokens": 300 } } }
        }),
    ]);
    fs::write(
        dir.join(format!("rollout-2026-10-08T12-00-00-{CODEX_ID}.jsonl")),
        text,
    )
    .unwrap();
}

fn write_agy(fixture: &Fixture) {
    let dir = fixture
        .homes
        .agy
        .join("brain")
        .join(AGY_ID)
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&dir).unwrap();
    let stamp = now_iso();
    fs::write(
        dir.join("transcript.jsonl"),
        lines(&[
            serde_json::json!({ "type": "USER_INPUT", "source": "USER_EXPLICIT", "created_at": stamp, "content": "hi" }),
            serde_json::json!({ "type": "PLANNER_RESPONSE", "created_at": stamp, "input_tokens": 700, "cache_read_tokens": 200, "output_tokens": 50 }),
        ]),
    )
    .unwrap();
    fs::create_dir_all(&fixture.homes.agy).unwrap();
    let history = lines(&[
        serde_json::json!({ "display": "hi", "timestamp": Local::now().timestamp_millis(), "workspace": "C:\\work\\acme-web", "conversationId": AGY_ID }),
    ]);
    fs::write(fixture.homes.agy.join("history.jsonl"), history).unwrap();
}

fn now() -> i64 {
    Local::now().timestamp_millis()
}

#[test]
fn reads_claude_and_codex_from_their_folders_and_groups_by_project() {
    let fixture = scratch("both-agents");
    write_claude(
        &fixture,
        serde_json::json!({ "input_tokens": 100, "output_tokens": 400, "cache_creation_input_tokens": 500, "cache_read_input_tokens": 9000 }),
    );
    write_codex(&fixture);
    let mut service = UsageService::new(fixture.root.join("usage-history.json"));
    let report = service.report(&fixture.homes, UsageRange::Days7, now(), &fixture.projects);
    assert!(report.has_tokens);
    let sources: Vec<(Agent, bool, usize)> = report
        .sources
        .iter()
        .map(|source| (source.agent, source.found, source.files))
        .collect();
    assert_eq!(
        sources,
        [
            (Agent::Claude, true, 1),
            (Agent::Codex, true, 1),
            (Agent::Agy, false, 0)
        ]
    );
    let by_agent: Vec<(Agent, f64, f64)> = report
        .by_agent
        .iter()
        .map(|row| (row.agent, row.tokens, row.cache_read))
        .collect();
    assert_eq!(
        by_agent,
        [
            (Agent::Claude, 1000.0, 9000.0),
            (Agent::Codex, 1300.0, 4000.0),
            (Agent::Agy, 0.0, 0.0)
        ]
    );
    assert_eq!(report.by_project.len(), 1);
    assert_eq!(
        (
            report.by_project[0].project.as_str(),
            report.by_project[0].tokens,
            report.by_project[0].sessions
        ),
        ("acme-web", 2300.0, 2)
    );
    assert_eq!(report.by_project[0].top_agent, Some(Agent::Codex));
    assert_eq!(
        report.buckets.last().unwrap().per_agent.claude.tokens,
        1000.0
    );
}

#[test]
fn reads_antigravity_from_history_and_its_transcripts() {
    let fixture = scratch("agy");
    write_agy(&fixture);
    let report = UsageService::new(fixture.root.join("h.json")).report(
        &fixture.homes,
        UsageRange::Days7,
        now(),
        &fixture.projects,
    );
    assert!(report.sources.contains(&dawsha_usage::report::UsageSource {
        agent: Agent::Agy,
        found: true,
        files: 1
    }));
    let agy = report
        .by_agent
        .iter()
        .find(|row| row.agent == Agent::Agy)
        .unwrap();
    assert_eq!(
        (agy.tokens, agy.cache_read, agy.sessions),
        (750.0, 200.0, 1)
    );
    assert_eq!(report.by_project[0].project, "acme-web");
}

#[test]
fn an_unreadable_session_file_is_left_out_without_failing_the_report() {
    let fixture = scratch("unreadable");
    let dir = fixture.homes.claude.join("projects").join("slug");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(dir.join(format!("{CLAUDE_ID}.jsonl"))).unwrap();
    let report = UsageService::new(fixture.root.join("h.json")).report(
        &fixture.homes,
        UsageRange::Days7,
        now(),
        &fixture.projects,
    );
    assert!(report.sources[0].found);
    assert_eq!(report.sources[0].files, 0);
}

#[test]
fn starts_empty_when_the_history_file_is_damaged_or_missing() {
    let fixture = scratch("damaged");
    let path = fixture.root.join("usage-history.json");
    fs::write(&path, "{ not json").unwrap();
    let mut service = UsageService::new(path);
    service.load();
    let report = service.report(&fixture.homes, UsageRange::Days7, now(), &fixture.projects);
    assert!(!report.has_cost);
    assert!(report.limits.is_empty());
    let mut missing = UsageService::new(fixture.root.join("nothing-here.json"));
    missing.load();
    assert!(missing.history().costs.is_empty());
}

#[test]
fn exports_the_csv_under_its_name_with_a_byte_order_mark_and_reveals_only_that_file() {
    let fixture = scratch("export");
    write_claude(
        &fixture,
        serde_json::json!({ "input_tokens": 100, "output_tokens": 100 }),
    );
    let mut service = UsageService::new(fixture.root.join("h.json"));
    let request = ExportRequest::parse("month", "dayProjectAgent").unwrap();
    let folder = fixture.root.join("exports dir مجلد");
    fs::create_dir_all(&folder).unwrap();
    let path = service
        .export(&fixture.homes, &folder, request, now(), &fixture.projects)
        .unwrap();
    assert!(path.starts_with(&folder));
    assert!(path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("dawsha-usage-this-month-"));
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..3], "\u{feff}".as_bytes());
    let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
    assert!(
        text.starts_with("date,project,agent,model,input,output,cache read,cache write,cost\r\n")
    );
    assert!(text.contains(",acme-web,Claude,,100,100,0,0,"));
    assert!(service.reveal_export(&path));
    assert!(!service.reveal_export(&folder.join("other.csv")));
}

#[test]
fn an_export_request_with_unknown_names_is_refused_with_a_plain_message() {
    assert_eq!(
        ExportRequest::parse("year", "day").unwrap_err(),
        "Choose a range and how to group the rows."
    );
    assert!(ExportRequest::parse("all", "session").is_ok());
}
