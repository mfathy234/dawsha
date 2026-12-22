use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, AskSessionWait, Msg};
use dawsha_desktop::ask_agent::{
    ask_code_message, choose_session, database_selection_matches, format_cpu_profile,
    format_database_message, format_query_error_message, format_service_logs,
    format_service_message, parse_http_log_row, query_error_action_visible, service_row_can_ask,
    CpuHotspot, SessionChoice, SessionOption,
};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, TabBody};
use dawsha_desktop::settings::Settings;

fn app_with_agents(commands: &[&str]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    for (index, command) in commands.iter().enumerate() {
        let session = SessionId(u64::try_from(index).unwrap_or_default() + 1);
        apply(
            &mut app,
            Message::Info {
                session,
                command: (*command).into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: 4,
                rows: 1,
                lines: vec![String::new()],
                styles: vec![],
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app.unsent.clear();
    app
}

#[test]
fn code_message_keeps_electron_text_limits_and_arabic() {
    let arabic_path = "src/\u{0645}\u{0644}\u{0641}.rs";
    let arabic_preview = "load(\u{0645}\u{0631}\u{062d}\u{0628}\u{0627})";
    let message = ask_code_message(
        arabic_path,
        4,
        6,
        Some("load"),
        &"x".repeat(1201),
        &[("src/b.rs", 9, arabic_preview)],
        false,
    );
    assert!(message.starts_with(&format!("About @{arabic_path}#L4-6 (load):\n\n```\n")));
    assert!(message.contains(&format!("{}\n…", "x".repeat(1200))));
    assert!(message.contains(&format!("Used here:\n- src/b.rs:9  {arabic_preview}")));
    assert!(message.ends_with("\n\n"));
}

#[test]
fn code_message_uses_electron_utf16_limit_without_splitting_arabic() {
    let selection = format!("{}😀tail", "م".repeat(1199));
    let message = ask_code_message("src/ملف.rs", 1, 1, None, &selection, &[], false);
    assert!(message.contains(&"م".repeat(1199)));
    assert!(!message.contains("😀tail"));
    assert!(message.contains('…'));
}

#[test]
fn code_message_shows_name_guesses_and_reference_count() {
    let references = (1..=11)
        .map(|line| ("a.ts", line, " call() "))
        .collect::<Vec<_>>();
    let message = ask_code_message("a.ts", 2, 2, None, "", &references, true);
    assert!(message.contains("Used here, best guesses found by name:"));
    assert!(message.contains("- and 3 more"));
    assert!(!message.contains("```"));
}

#[test]
fn database_message_matches_electron_schema_prompt() {
    let message = format_database_message(
        "PostgreSQL",
        Some("shop"),
        Some("public"),
        "orders",
        &[
            ("id", "integer", false, true),
            ("name", "text", true, false),
        ],
    );
    assert_eq!(message, "Help me with the PostgreSQL table shop.public.orders.\n\nColumns (2):\n- id: integer, primary key, not null\n- name: text, nullable\n\nReview this schema against the code in this project: which entities, queries or migrations use it, and what should change or be indexed?\n");
}

#[test]
fn stale_database_columns_are_rejected_after_selection_changes() {
    assert!(database_selection_matches(
        ("conn-a", "public", "orders"),
        ("conn-a", "public", "orders")
    ));
    assert!(!database_selection_matches(
        ("conn-a", "public", "customers"),
        ("conn-a", "public", "orders")
    ));
    assert!(!database_selection_matches(
        ("conn-b", "public", "orders"),
        ("conn-a", "public", "orders")
    ));
}

#[test]
fn database_schema_column_overflow_uses_real_ellipsis() {
    let columns = (0..81)
        .map(|index| (format!("col_{index}"), "text".to_string(), true, false))
        .collect::<Vec<_>>();
    let borrowed = columns
        .iter()
        .map(|(name, kind, nullable, primary)| (name.as_str(), kind.as_str(), *nullable, *primary))
        .collect::<Vec<_>>();
    let message = format_database_message("SQLite", None, None, "items", &borrowed);
    assert!(message.contains("- … and 1 more"));
}

#[test]
fn sqlite_schema_metadata_query_reads_type_nullability_and_primary_key() {
    use dawsha_db::sqlite_client::SqliteClient;
    use dawsha_db::types::{Driver, RunOptions};
    use std::path::PathBuf;

    let folder = std::env::temp_dir().join(format!("dawsha-ask-schema-{}", std::process::id()));
    let database: PathBuf = folder.join("schema test.sqlite");
    std::fs::create_dir_all(&folder).expect("make process temp folder");
    let client = SqliteClient::open(&database, false).expect("open owned test database");
    client
        .execute_batch(
            "CREATE TABLE orders (id INTEGER PRIMARY KEY, name TEXT NOT NULL, note TEXT);",
        )
        .expect("create owned test table");
    let quoted = "orders".replace('\'', "''");
    let result = client
        .query(
            &format!("SELECT name,type,\"notnull\",pk FROM pragma_table_info('{quoted}')"),
            RunOptions {
                max_rows: 1000,
                timeout_ms: 3000,
                read_only: true,
            },
        )
        .expect("read owned test schema");
    assert_eq!(result.rows.len(), 3);
    assert_eq!(result.rows[0][0].as_str(), Some("id"));
    assert_eq!(result.rows[0][1].as_str(), Some("INTEGER"));
    assert_eq!(result.rows[0][3].as_i64(), Some(1));
    assert_eq!(result.rows[1][2].as_i64(), Some(1));
    drop(client);
    std::fs::remove_dir_all(folder).expect("remove owned test folder");
}

#[test]
fn query_error_message_contains_both_error_and_sql() {
    assert_eq!(
        format_query_error_message("select * from orders", "relation missing"),
        "Help me understand this database query error.\n\nError: relation missing\n\nQuery:\n```sql\nselect * from orders\n```\n"
    );
}

#[test]
fn service_message_uses_problem_logs_and_masks_secrets() {
    let logs = format_service_logs(&[("info", "ready"), ("error", "failed token=secret123")]);
    let message = format_service_message("web", Some(8080), None, Some("app"), None, &logs);
    assert!(message.contains("Help me debug the service web on port 8080 in app."));
    assert!(message.contains("failed token=[masked]"));
    assert!(message.contains("Find the likely cause in this project"));
}

#[test]
fn service_logs_match_electron_caps_and_preserve_arabic() {
    let rows = (0..45)
        .map(|index| ("info", if index == 44 { "مرحبا" } else { "line" }))
        .collect::<Vec<_>>();
    let logs = format_service_logs(&rows);
    assert_eq!(logs.len(), 40);
    assert_eq!(logs.last().map(String::as_str), Some("مرحبا"));
    assert_eq!(format_service_logs(&[]), Vec::<String>::new());
}

#[test]
fn service_log_masking_matches_electron_cases_and_outputs() {
    let cases = [
        (
            "npm test --token=\"private-value\"",
            "npm test --token=[masked]",
        ),
        (
            "API_KEY='private-value' npm test",
            "API_KEY=[masked] npm test",
        ),
        (
            "npm login --password private-value",
            "npm login --password [masked]",
        ),
        (
            "curl -H \"Authorization: Bearer private-value\"",
            "curl -H \"Authorization: Bearer [masked]",
        ),
        (
            "curl https://user:private-value@example.com",
            "curl https://[masked]@example.com",
        ),
        (
            "npm --client-secret \"private-value\"",
            "npm --client-secret [masked]",
        ),
        (
            "sent Authorization Bearer abc.def-ghi_123 to the API",
            "sent Authorization Bearer [masked] to the API",
        ),
        ("token=abc123 ok", "token=[masked] ok"),
        ("password=hunter2", "password=[masked]"),
        ("key=XYZ&next=1", "key=[masked]&next=1"),
        ("api_key=zz9 secret=qq", "api_key=[masked] secret=[masked]"),
        ("monkey=banana", "monkey=banana"),
        (
            "used sk-proj-abcdefghijklmnop1234 today",
            "used sk-[masked] today",
        ),
        ("id a1b2c3d4e5f6a1b2c3d4e5f6 end", "id [masked] end"),
        ("blob QWxhZGRpbjpvcGVuIHNlc2FtZQ== end", "blob [masked] end"),
        (
            "Authorization: Basic dXNlcjpwYXNzd29yZA==",
            "Authorization: Basic [masked]",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(
            format_service_logs(&[("error", input)])
                .first()
                .map(String::as_str),
            Some(expected),
            "masking {input}"
        );
    }
}

#[test]
fn service_request_rows_are_askable_with_the_same_http_parse() {
    let request = parse_http_log_row("12:00:01.123 ERROR GET /orders/7  500");
    assert_eq!(
        request,
        Some(dawsha_desktop::ask_agent::HttpLogRequest {
            method: "GET".into(),
            path: "/orders/7".into(),
            status: 500,
        })
    );
    assert!(service_row_can_ask(
        "info",
        "12:00:01.123 INFO POST /orders  201"
    ));
    assert!(service_row_can_ask("warn", "ordinary warning"));
    assert!(!service_row_can_ask("info", "ordinary output"));
}

#[test]
fn database_error_action_only_shows_for_a_failed_idle_query() {
    assert!(query_error_action_visible(true, false, false));
    assert!(!query_error_action_visible(false, false, false));
    assert!(!query_error_action_visible(true, true, false));
    assert!(!query_error_action_visible(true, false, true));
}

#[test]
fn services_cache_a_question_for_each_request_row() {
    let mut state = dawsha_desktop::services_ui::ServicesState::new();
    state
        .runs
        .push(dawsha_services::run_processes::RunSnapshot {
            id: "run-1".into(),
            command_id: "api".into(),
            name: "Api".into(),
            project_id: "project".into(),
            folder: "C:\\work\\project".into(),
            cwd: "C:\\work\\project".into(),
            display: "dotnet run".into(),
            status: dawsha_services::run_processes::RunStatus::Running,
            output: "12:00:01.123 ERROR GET /orders/7  500".into(),
            exit_code: None,
            started_at: 1,
        });
    state.refresh_ask_prompt();
    assert!(state.ask_prompt.is_some());
    assert!(state
        .ask_row_prompts
        .first()
        .and_then(Option::as_deref)
        .is_some_and(|text| text.contains("Request: GET /orders/7 returned 500")));
    assert_eq!(state.ask_folder.as_deref(), Some("C:\\work\\project"));
}

#[test]
fn profiler_message_matches_cpu_summary_shape() {
    let message = format_cpu_profile(
        "Api",
        &[CpuHotspot {
            name: "Controller.Handle",
            self_percent: 12.5,
            total_percent: 50.0,
            source: None,
        }],
    );
    assert!(message.contains("1. Controller.Handle: self 12.5%, total 50.0%"));
    assert!(message.ends_with("\n"));
}

#[test]
fn session_choice_selects_only_live_agent_sessions() {
    let sessions = [
        SessionOption {
            id: 1,
            title: "shell",
            agent: false,
            live: true,
        },
        SessionOption {
            id: 2,
            title: "Claude",
            agent: true,
            live: true,
        },
        SessionOption {
            id: 3,
            title: "Codex",
            agent: true,
            live: false,
        },
        SessionOption {
            id: 4,
            title: "Agy",
            agent: true,
            live: true,
        },
    ];
    assert_eq!(choose_session(&sessions), SessionChoice::Menu(vec![2, 4]));
    assert_eq!(choose_session(&sessions[..1]), SessionChoice::None);
    assert_eq!(choose_session(&sessions[1..2]), SessionChoice::Single(2));
}

#[test]
fn one_live_agent_receives_prompt_without_enter() {
    let mut app = app_with_agents(&["claude"]);
    let _ = update(&mut app, Msg::AskAgent("About @src/a.rs\n\n".into(), None));
    assert!(
        matches!(app.unsent.as_slice(), [Message::Input { session: SessionId(1), bytes }] if bytes == b"\x1b[200~About @src/a.rs\n\n\x1b[201~")
    );
    assert!(app.ask_prompt.is_none());
}

#[test]
fn ask_sends_hostile_multiline_text_as_a_safe_bracketed_paste() {
    let mut app = app_with_agents(&["claude"]);
    let _ = update(
        &mut app,
        Msg::AskAgent("first\nsecond\x1b[201~\x03".into(), None),
    );
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { bytes, .. }]
            if bytes == b"\x1b[200~first\nsecond\x1b[201~"
    ));
}

#[test]
fn multiple_live_agents_open_picker_and_no_agents_offer_start() {
    let mut app = app_with_agents(&["claude", "codex"]);
    let _ = update(&mut app, Msg::AskAgent("prompt".into(), None));
    assert_eq!(app.ask_prompt.as_deref(), Some("prompt"));
    assert!(app.unsent.is_empty());

    let mut empty = app_with_agents(&["powershell"]);
    let _ = update(&mut empty, Msg::AskAgent("prompt".into(), None));
    assert!(empty.show_new);
    assert_eq!(empty.ask_prompt.as_deref(), Some("prompt"));
    assert_eq!(empty.status, "Open a session first.");
}

#[test]
fn starting_an_agent_session_inserts_the_pending_prompt_without_enter() {
    let mut app = app_with_agents(&[]);
    app.ask_prompt = Some("prompt without submit".into());
    app.ask_request = Some(5);
    app.ask_launching = true;
    apply(
        &mut app,
        Message::SpawnAskResult {
            request: 5,
            session: Some(SessionId(7)),
        },
    );
    apply(
        &mut app,
        Message::Info {
            session: SessionId(7),
            command: "claude".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SessionId(7),
            generation: 1,
            seq: 0,
            cols: 4,
            rows: 1,
            lines: vec!["ready".into()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    assert!(app.unsent.is_empty());
    if let Some(wait) = app.ask_wait.as_mut() {
        wait.last_output = Some(std::time::Instant::now() - std::time::Duration::from_millis(601));
    }
    let _ = update(&mut app, Msg::Tick);
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { session: SessionId(7), bytes }] if bytes == b"\x1b[200~prompt without submit\x1b[201~"
    ));
    assert!(app.ask_prompt.is_none());
}

#[test]
fn closing_the_new_session_menu_drops_its_prompt_and_late_spawn_result() {
    let mut app = app_with_agents(&[]);
    let _ = update(&mut app, Msg::AskAgent("question".into(), None));
    let request = app.ask_request.expect("ask launch request");
    assert_eq!(app.ask_prompt.as_deref(), Some("question"));
    let _ = update(&mut app, Msg::CancelAskAgent);
    apply(
        &mut app,
        Message::SpawnAskResult {
            request,
            session: Some(SessionId(88)),
        },
    );
    assert!(app.ask_prompt.is_none());
    assert!(app.ask_session.is_none());
}

#[test]
fn failed_or_unrelated_session_start_drops_the_pending_question() {
    let mut failed = app_with_agents(&[]);
    let _ = update(&mut failed, Msg::AskAgent("question".into(), None));
    let request = failed.ask_request.expect("ask launch request");
    apply(
        &mut failed,
        Message::SpawnAskResult {
            request,
            session: None,
        },
    );
    assert!(failed.ask_prompt.is_none());

    let mut unrelated = app_with_agents(&[]);
    let _ = update(&mut unrelated, Msg::AskAgent("question".into(), None));
    let request = unrelated.ask_request.expect("ask launch request");
    apply(
        &mut unrelated,
        Message::SpawnAskResult {
            request,
            session: Some(SessionId(88)),
        },
    );
    apply(
        &mut unrelated,
        Message::Snapshot(Snapshot {
            session: SessionId(89),
            generation: 1,
            seq: 0,
            cols: 4,
            rows: 1,
            lines: vec![String::new()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    assert!(unrelated.ask_prompt.is_none());
}

#[test]
fn session_in_the_question_folder_is_chosen_first() {
    let mut app = app_with_agents(&["claude", "codex"]);
    for (index, pane) in app.panes.iter_mut().enumerate() {
        pane.launch = Some(dawsha_supervisor::pane_env::Launch {
            pid: 0,
            started_at: 0,
            cwd: if index == 1 {
                "C:\\work\\project".into()
            } else {
                "C:\\work\\other".into()
            },
        });
    }
    let _ = update(
        &mut app,
        Msg::AskAgent("project question".into(), Some("c:/WORK/project/".into())),
    );
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input {
            session: SessionId(2),
            ..
        }]
    ));
}

#[test]
fn a_new_session_question_waits_for_output_to_quiet_or_timeout() {
    let mut app = app_with_agents(&["claude"]);
    let now = std::time::Instant::now();
    app.ask_prompt = Some("question".into());
    app.ask_request = Some(11);
    app.ask_session = Some(SessionId(1));
    app.ask_wait = Some(AskSessionWait {
        request: 11,
        session: SessionId(1),
        started: now - std::time::Duration::from_secs(2),
        first_output: Some(now - std::time::Duration::from_secs(2)),
        last_output: Some(now),
    });
    let _ = update(&mut app, Msg::Tick);
    assert!(app.unsent.is_empty());

    if let Some(wait) = app.ask_wait.as_mut() {
        wait.last_output = Some(now - std::time::Duration::from_millis(601));
    }
    let _ = update(&mut app, Msg::Tick);
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { session: SessionId(1), bytes }]
            if bytes == b"\x1b[200~question\x1b[201~"
    ));
}

#[test]
fn late_code_context_is_ignored_after_a_newer_request_or_folder_change() {
    let mut app = app_with_agents(&["claude"]);
    app.files.folder = Some("C:\\work\\project".into());
    app.files.tabs = vec![OpenTab {
        path: "src/main.rs".into(),
        body: TabBody::Loading,
        line: None,
    }];
    app.files.active = Some(0);
    app.files.ask_agent_run = 4;

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::AskAgentDone(
            3,
            "C:\\work\\project".into(),
            "src/main.rs".into(),
            Ok("old question".into()),
        )),
    );
    assert!(app.ask_prompt.is_none());
    assert!(app.unsent.is_empty());

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::AskAgentDone(
            4,
            "C:\\work\\other".into(),
            "src/main.rs".into(),
            Ok("old folder question".into()),
        )),
    );
    assert!(app.ask_prompt.is_none());
    assert!(app.unsent.is_empty());
}
