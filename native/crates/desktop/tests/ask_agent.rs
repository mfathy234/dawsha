use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::ask_agent::{
    ask_code_message, format_cpu_profile, format_query_error_message, CpuHotspot,
};
use dawsha_desktop::settings::Settings;

fn pane(app: &mut App, id: u64, command: &str) {
    let session = SessionId(id);
    apply(
        app,
        Message::Info {
            session,
            command: command.into(),
        },
    );
    apply(
        app,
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

fn app_with_agents(commands: &[&str]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    for (id, command) in (1..).zip(commands) {
        pane(&mut app, id, command);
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
fn error_text_is_masked_as_the_released_app_masks_it() {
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
            format_query_error_message("q", input).lines().nth(2),
            Some(format!("Error: {expected}").as_str()),
            "masking {input}"
        );
    }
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
fn a_question_goes_as_one_unsent_paste_and_never_as_typed_keys() {
    let mut app = app_with_agents(&["claude"]);
    let _ = update(&mut app, Msg::AskAgent("first\nsecond\r".into(), None));
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::PasteText { session: SessionId(1), text }] if text == "first\nsecond\r"
    ));
}

#[test]
fn nothing_is_sent_until_a_session_is_chosen() {
    let mut app = app_with_agents(&["claude", "codex"]);
    let _ = update(&mut app, Msg::AskAgent("question".into(), None));
    assert!(app.unsent.is_empty());
    let _ = update(&mut app, Msg::CancelAskAgent);
    let _ = update(&mut app, Msg::AskAgentTo(SessionId(1)));
    assert!(app.unsent.is_empty());
}

#[test]
fn a_new_session_gets_the_question_only_when_it_is_the_one_that_was_started() {
    let mut app = app_with_agents(&[]);
    let _ = update(&mut app, Msg::AskAgent("question".into(), None));
    let _ = update(&mut app, Msg::StartAskAgent(1));
    let request = app.ask.next_request;
    app.unsent.clear();
    apply(
        &mut app,
        Message::SpawnAskResult {
            request: request + 1,
            session: Some(SessionId(9)),
        },
    );
    pane(&mut app, 9, "claude");
    let _ = update(&mut app, Msg::Tick);
    assert!(!app
        .unsent
        .iter()
        .any(|message| matches!(message, Message::PasteText { .. })));
    assert!(app.ask.pending.is_some());
}

#[test]
fn secrets_in_a_query_and_its_error_are_masked() {
    let prompt = format_query_error_message(
        "CREATE LOGIN a WITH PASSWORD = 'hunter2'; ALTER USER b IDENTIFIED BY 'hunter3'",
        "cannot open postgres://admin:hunter4@db/shop; Server=x;Pwd=hunter 5;token=hunter6",
    );
    assert!(!prompt.contains("hunter"), "{prompt}");
    assert!(prompt.contains("postgres://[masked]@db/shop"));
}

#[test]
fn literal_secrets_in_selected_code_are_masked_and_names_are_kept() {
    let prompt = ask_code_message(
        "src/db.rs",
        1,
        2,
        None,
        "let token = next_token();\nlet password = \"hunter2\";\nServer=x;Password=hunter3;",
        &[(".env", 1, "API_KEY=hunter4")],
        false,
    );
    assert!(!prompt.contains("hunter"), "{prompt}");
    assert!(prompt.contains("let token = next_token();"));
}
