//! Tests for cross-agent worker identity, persistence and status decisions.

use dawsha_agents::workers::{
    choose_parent, parse_agent_command, status, AgentKind, LinkFile, LinkRecord, ProcessRecord,
    WorkerStatus,
};
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn both_inherited_ids_follow_the_nearest_agent_and_never_link_to_the_worker_itself() {
    let child = ProcessRecord::new(88, AgentKind::Codex, vec!["codex".into(), "exec".into()])
        .with_parent(87)
        .with_session("child-codex")
        .with_ids(Some("parent-claude"), Some("child-codex"));
    let parent = ProcessRecord::new(87, AgentKind::Claude, vec!["claude".into(), "-p".into()]);
    assert_eq!(
        choose_parent(&child, &[parent]),
        Some((AgentKind::Claude, "parent-claude".into()))
    );
    let same_agent = ProcessRecord::new(89, AgentKind::Codex, vec!["codex".into(), "exec".into()])
        .with_session("same-session")
        .with_ids(None, Some("same-session"));
    assert_eq!(choose_parent(&same_agent, &[]), None);
}

#[test]
fn interactive_and_app_server_commands_are_not_workers() {
    assert_eq!(
        parse_agent_command(AgentKind::Codex, &["codex".into(), "exec".into()]),
        Some(AgentKind::Codex)
    );
    assert_eq!(
        parse_agent_command(AgentKind::Claude, &["claude".into(), "--print".into()]),
        Some(AgentKind::Claude)
    );
    assert_eq!(
        parse_agent_command(AgentKind::Codex, &["codex".into(), "--app-server".into()]),
        None
    );
    assert_eq!(
        parse_agent_command(AgentKind::Claude, &["claude".into()]),
        None
    );
}

#[test]
fn both_agent_directions_are_linkable_through_script_arguments() {
    let claude_parent =
        ProcessRecord::new(30, AgentKind::Claude, vec!["claude".into(), "-p".into()])
            .with_session("claude-parent");
    let codex_child = ProcessRecord::new(
        31,
        AgentKind::Codex,
        vec![
            "node".into(),
            "wrapper.js".into(),
            "codex".into(),
            "exec".into(),
        ],
    )
    .with_parent(30);
    assert_eq!(
        choose_parent(&codex_child, &[claude_parent]),
        Some((AgentKind::Claude, "claude-parent".into()))
    );

    let codex_parent =
        ProcessRecord::new(40, AgentKind::Codex, vec!["codex".into(), "exec".into()])
            .with_session("codex-parent");
    let claude_child = ProcessRecord::new(
        41,
        AgentKind::Claude,
        vec!["claude".into(), "--print".into()],
    )
    .with_parent(40);
    assert_eq!(
        choose_parent(&claude_child, &[codex_parent]),
        Some((AgentKind::Codex, "codex-parent".into()))
    );
}

#[test]
fn status_keeps_live_quiet_process_running_and_stops_only_gone_workers() {
    assert_eq!(status(true, true, false), WorkerStatus::Running);
    assert_eq!(status(true, false, false), WorkerStatus::Running);
    assert_eq!(status(false, true, false), WorkerStatus::Stopped);
    assert_eq!(status(false, true, true), WorkerStatus::Done);
}

#[test]
fn link_file_validates_and_keeps_newest_five_hundred() {
    let mut file = LinkFile::default();
    for index in 0..505 {
        file.push(LinkRecord {
            child_agent: AgentKind::Claude,
            child_id: format!("child-{index}"),
            parent_agent: AgentKind::Codex,
            parent_id: "parent".into(),
            started_at_ms: i64::from(index),
        });
    }
    assert_eq!(file.records().len(), 500);
    assert_eq!(file.records()[0].child_id, "child-5");
    let encoded = file.to_json();
    let decoded = LinkFile::from_json(&encoded);
    assert_eq!(decoded.records().len(), 500);
    assert!(LinkFile::from_json(r#"{"links":[{"child_agent":"claude","child_id":"../x","parent_agent":"codex","parent_id":"p","started_at_ms":0}]}"#).records().is_empty());
}

#[test]
fn exact_parent_id_is_validated() {
    assert!(LinkRecord::new(AgentKind::Claude, "id-1", AgentKind::Codex, "id_2", 1).is_some());
    assert!(LinkRecord::new(AgentKind::Claude, "../id", AgentKind::Codex, "id_2", 1).is_none());
}

#[test]
fn link_file_round_trips_through_a_temp_data_folder() {
    let dir =
        std::env::temp_dir().join(format!("dawsha-worker-links-{}", crate::support::unique()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut file = LinkFile::default();
    file.push(
        LinkRecord::new(AgentKind::Claude, "child", AgentKind::Codex, "parent", 42)
            .expect("valid fixture"),
    );
    file.save(&dir).expect("save temp links");
    assert_eq!(
        LinkFile::load(&dir).expect("load temp links").records(),
        file.records()
    );
    let second = LinkRecord::new(AgentKind::Claude, "child-2", AgentKind::Codex, "parent", 43)
        .expect("valid second fixture");
    file.push(second);
    file.save(&dir).expect("replace temp links atomically");
    assert_eq!(
        LinkFile::load(&dir).expect("reload temp links").records(),
        file.records()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn environment_reader_returns_only_the_two_valid_ids() {
    use dawsha_agents::workers::environment_ids;
    let block = "SECRET_TOKEN=not-for-output\0CLAUDE_CODE_SESSION_ID=claude-7\0CODEX_THREAD_ID=codex_8\0OTHER=hidden\0";
    let (claude, codex) = environment_ids(&block.encode_utf16().collect::<Vec<_>>());
    assert_eq!(claude.as_deref(), Some("claude-7"));
    assert_eq!(codex.as_deref(), Some("codex_8"));
}

#[test]
fn log_match_refuses_ties_and_consumes_a_log_once() {
    use dawsha_agents::workers::{match_log, LogCandidate};
    let at = UNIX_EPOCH + Duration::from_secs(100);
    let logs = vec![
        LogCandidate::new("one", "C:\\项目", at),
        LogCandidate::new("two", "C:\\项目", at),
    ];
    assert_eq!(match_log("C:\\项目", at, &logs, &[]), None);
    let one = vec![LogCandidate::new("one", "C:\\项目", at)];
    assert_eq!(match_log("C:\\项目", at, &one, &[]).as_deref(), Some("one"));
    assert_eq!(match_log("C:\\项目", at, &one, &["one".into()]), None);
}

#[test]
fn printed_id_fallback_requires_an_exact_non_interactive_log() {
    use dawsha_agents::workers::printed_log_id;
    let printed = vec!["child-1".to_string(), "child-2".to_string()];
    assert_eq!(
        printed_log_id(&printed, &["child-2".to_string()]).as_deref(),
        Some("child-2")
    );
    assert_eq!(printed_log_id(&printed, &[]), None);
    assert_eq!(printed_log_id(&printed, &printed), None);
}

#[test]
fn claude_pid_session_file_is_read_only_inside_the_provided_sessions_folder() {
    use dawsha_agents::workers::claude_session_file_id;
    let root = std::env::temp_dir().join(format!(
        "dawsha-worker-session-{}",
        crate::support::unique()
    ));
    let outside = std::env::temp_dir().join(format!(
        "dawsha-worker-outside-{}",
        crate::support::unique()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_file(&outside);
    std::fs::create_dir_all(&root).expect("create temp sessions folder");
    let inside = root.join("42.json");
    std::fs::write(&inside, r#"{"sessionId":"worker-42"}"#).expect("write session fixture");
    std::fs::write(&outside, r#"{"sessionId":"outside"}"#).expect("write outside fixture");
    assert_eq!(
        claude_session_file_id(&inside, &root).as_deref(),
        Some("worker-42")
    );
    assert_eq!(claude_session_file_id(&outside, &root), None);
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_file(outside);
}

#[test]
fn non_interactive_log_discovery_reads_only_canonical_temp_roots() {
    use dawsha_agents::workers::{discover_session_logs, AgentKind};
    let root = std::env::temp_dir().join(format!(
        "dawsha-worker-discovery-{}",
        crate::support::unique()
    ));
    let claude = root.join("claude-projects");
    let codex = root.join("codex-sessions");
    let _ = std::fs::remove_dir_all(&root);
    let project = claude.join("C--Users-Name-مشروع");
    let rollout_dir = codex.join("2026").join("12").join("22");
    std::fs::create_dir_all(&project).expect("create temp Claude project");
    std::fs::create_dir_all(&rollout_dir).expect("create temp Codex rollout folder");
    let claude_id = "12345678-1234-1234-1234-123456789abc";
    std::fs::write(
        project.join(format!("{claude_id}.jsonl")),
        r#"{"type":"user","timestamp":"2026-12-22T06:00:00Z","entrypoint":"sdk-cli","cwd":"C:\\Users\\Name\\مشروع"}"#,
    )
    .expect("write Claude worker fixture");
    let codex_id = "abcdef12-1234-1234-1234-123456789abc";
    let rollout = format!("rollout-2026-12-22T06-00-00-{codex_id}.jsonl");
    std::fs::write(
        rollout_dir.join(rollout),
        format!(r#"{{"type":"session_meta","payload":{{"id":"{codex_id}","cwd":"C:\\Users\\Name\\مشروع","timestamp":"2026-12-22T06:00:00Z","originator":"codex_exec"}}}}"#),
    )
    .expect("write Codex worker fixture");

    let now = std::time::SystemTime::now() + Duration::from_secs(120);
    let logs = discover_session_logs(&claude, &codex, now);
    assert_eq!(logs.len(), 2);
    assert!(logs
        .iter()
        .any(|entry| entry.agent == AgentKind::Claude && entry.id == claude_id));
    assert!(logs
        .iter()
        .any(|entry| entry.agent == AgentKind::Codex && entry.id == codex_id));
    let canonical_root = std::fs::canonicalize(&root).expect("canonical temp root");
    assert!(logs
        .iter()
        .all(|entry| entry.path.starts_with(&canonical_root)));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn worker_log_reader_does_not_return_unrelated_environment_secrets() {
    use dawsha_agents::worker_logs::{parse_worker_log, WorkerState};
    use dawsha_agents::workers::AgentKind;
    let row = parse_worker_log(
        AgentKind::Claude,
        "claude-id",
        "C:\\مشروع",
        100,
        r#"{"timestamp":"1970-01-01T00:00:02Z","type":"assistant","message":{"model":"sonnet","content":[{"type":"tool_use","name":"Read","input":{"file_path":"SECRET_TOKEN=hidden"}}],"usage":{"output_tokens":9},"stop_reason":"end_turn"}}"#,
        true,
    );
    assert_eq!(row.state, WorkerState::Done);
    assert_eq!(row.title, "مشروع");
    assert_eq!(row.tokens, 9);
    assert!(!format!("{row:?}").contains("SECRET_TOKEN"));
}

#[test]
fn printed_worker_ids_are_taken_only_from_parent_tool_results() {
    use dawsha_agents::worker_logs::printed_ids_from_tool_results;
    use dawsha_agents::workers::AgentKind;
    let id = "12345678-1234-1234-1234-123456789abc";
    let claude = format!(
        r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","content":"session id: {id}"}}]}}}}
{{"type":"user","message":{{"content":"session id: hidden-user-text"}}}}"#
    );
    assert_eq!(
        printed_ids_from_tool_results(AgentKind::Claude, &claude),
        vec![id]
    );
    let codex = format!(
        r#"{{"type":"response_item","payload":{{"type":"function_call_output","output":"{{\"type\":\"thread.started\",\"thread_id\":\"{id}\"}}"}}}}"#
    );
    assert_eq!(
        printed_ids_from_tool_results(AgentKind::Codex, &codex),
        vec![id]
    );
}

#[test]
fn damaged_worker_links_are_kept_aside_before_recovery() {
    let folder =
        std::env::temp_dir().join(format!("dawsha-links-damaged-{}", crate::support::unique()));
    std::fs::create_dir_all(&folder).expect("create isolated temp folder");
    let original = b"{ damaged worker links";
    std::fs::write(folder.join("agent-worker-links.json"), original)
        .expect("write damaged fixture");

    let loaded = LinkFile::load(&folder).expect("load and preserve damaged links");
    assert!(loaded.records().is_empty());
    let aside = folder.join(format!(
        "agent-worker-links.damaged-{}.json",
        std::process::id()
    ));
    assert_eq!(
        std::fs::read(aside).expect("read preserved links"),
        original
    );
    assert!(!folder.join("agent-worker-links.json").exists());

    std::fs::remove_dir_all(folder).expect("remove isolated temp folder");
}

#[test]
fn a_stopped_worker_is_not_running_and_one_asked_again_is_not_done() {
    use dawsha_agents::worker_logs::{parse_worker_log, WorkerState};
    use dawsha_agents::workers::AgentKind;
    let ended = r#"{"type":"assistant","message":{"stop_reason":"end_turn","content":[]}}"#;
    let asked = r#"{"type":"user","message":{"content":"One more thing"}}"#;
    let stopped = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
    let state =
        |log: String| parse_worker_log(AgentKind::Claude, "a", "C:\\w", 0, &log, true).state;
    assert_eq!(state(format!("{ended}\n{asked}\n")), WorkerState::Running);
    assert_eq!(state(format!("{asked}\n{stopped}\n")), WorkerState::Stopped);
}
