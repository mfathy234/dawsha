//! Tests for session inventory extracted from Claude and Codex logs.

use dawsha_agents::inventory::{parse_inventory, InventoryAgent};

#[test]
fn claude_inventory_collects_plan_connectors_skills_and_pull_requests() {
    let log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"plan-1","name":"TodoWrite","input":{"todos":[{"content":"Review changes","status":"in_progress"},{"content":"Run tests","status":"pending"}]}},{"type":"tool_use","id":"mcp-1","name":"mcp__github__list_pull_requests","input":{"query":"repo:org/app"}},{"type":"tool_use","id":"skill-1","name":"Skill","input":{"skill":"rust-patterns"}},{"type":"tool_use","id":"read-1","name":"Read","input":{"file_path":"C:\\work\\readme.md"}},{"type":"text","text":"Opened https://github.com/org/app/pull/42"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.plan.len(), 2);
    assert_eq!(inventory.plan[0].label, "Review changes");
    assert_eq!(inventory.plan[0].status, "in_progress");
    assert_eq!(inventory.connectors[0].name, "github");
    assert_eq!(inventory.connectors[0].calls, 1);
    assert_eq!(inventory.skills[0].name, "rust-patterns");
    assert_eq!(inventory.files_read, vec!["C:\\work\\readme.md"]);
    assert_eq!(inventory.pulls[0].url, "https://github.com/org/app/pull/42");
}

#[test]
fn codex_inventory_collects_helpers_and_connector_names_without_prompts() {
    let log = r#"{"type":"response_item","timestamp":"2026-12-22T06:00:00Z","payload":{"type":"function_call","call_id":"call-1","name":"mcp__linear__search_issues","arguments":{"query":"SECRET_PROMPT"},"namespace":"mcp__linear"}}
{"type":"event_msg","timestamp":"2026-12-22T06:00:01Z","payload":{"type":"collab_agent_spawn_end","new_thread_id":"child-1","new_agent_nickname":"reviewer"}}
{"type":"event_msg","payload":{"type":"agent_message","message":"Opened https://dev.azure.com/org/project/_git/repo/pullrequest/9"}}"#;
    let inventory = parse_inventory(InventoryAgent::Codex, log);
    assert_eq!(inventory.connectors[0].name, "linear");
    assert_eq!(inventory.helpers[0].label, "reviewer");
    assert_eq!(inventory.pulls.len(), 1);
    assert!(inventory.pulls[0].title.is_empty());
    assert_eq!(inventory.pulls[0].state, "seen");
    assert!(!format!("{inventory:?}").contains("SECRET_PROMPT"));
}

#[test]
fn empty_and_malformed_lines_produce_an_empty_inventory() {
    assert!(parse_inventory(InventoryAgent::Claude, "")
        .connectors
        .is_empty());
    assert!(parse_inventory(InventoryAgent::Codex, "not json\n{}")
        .helpers
        .is_empty());
}

#[test]
fn a_codex_plan_is_read_from_arguments_saved_as_text() {
    let log = r#"{"type":"response_item","payload":{"type":"function_call","name":"update_plan","arguments":"{\"plan\":[{\"step\":\"Build\",\"status\":\"completed\"},{\"step\":\"Test\",\"status\":\"in_progress\"}]}"}}"#;
    let plan = parse_inventory(InventoryAgent::Codex, log).plan;
    let read: Vec<_> = plan.iter().map(|s| (&*s.label, &*s.status)).collect();
    assert_eq!(read, [("Build", "completed"), ("Test", "in_progress")]);
}

#[test]
fn claude_task_files_give_the_whole_list_in_order() {
    let home = std::env::temp_dir().join(format!("dawsha-claude-tasks-{}", std::process::id()));
    let tasks = home.join("tasks").join("0f1e-2d3c");
    std::fs::create_dir_all(&tasks).expect("temp folder");
    for (name, text) in [
        (
            "10.json",
            r#"{"id":"10","subject":"راجع","activeForm":"يراجع","status":"in_progress"}"#,
        ),
        (
            "9.json",
            r#"{"id":"9","subject":"Build","status":"completed"}"#,
        ),
        (
            "11.json",
            r#"{"id":"11","subject":"Dropped","status":"deleted"}"#,
        ),
        ("12.json", r#"{"id":"12","subj"#),
        (".highwatermark", "12"),
    ] {
        std::fs::write(tasks.join(name), text).expect("temp file");
    }
    let projects = home.join("projects");
    let read = dawsha_agents::claude_tasks::read(&projects, "0f1e-2d3c");
    let list: Vec<_> = read
        .iter()
        .map(|s| (&*s.label, &*s.status, s.active.as_deref()))
        .collect();
    assert_eq!(
        list,
        [
            ("Build", "completed", None),
            ("راجع", "in_progress", Some("يراجع"))
        ]
    );
    assert!(dawsha_agents::claude_tasks::read(&projects, "../tasks/0f1e-2d3c").is_empty());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_replayed_record_counts_once_and_a_refused_read_lists_no_file() {
    let used = r#"{"uuid":"u1","type":"assistant","message":{"content":[{"type":"tool_use","id":"c","name":"Bash","input":{"command":"cargo test"}},{"type":"tool_use","id":"r","name":"Read","input":{"file_path":"C:\\work\\gone.rs"}}]}}"#;
    let refused = r#"{"uuid":"u2","type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"r","is_error":true,"content":"no such file"}]}}"#;
    let log = format!("{used}\n{refused}\n{used}\n");
    let found = parse_inventory(InventoryAgent::Claude, &log);
    assert_eq!(found.commands.count, 1);
    assert!(found.files.is_empty());
}

#[test]
fn a_codex_shell_call_is_a_command_once_with_its_failure() {
    let log = r#"{"type":"response_item","timestamp":"2026-12-22T06:00:00Z","payload":{"type":"function_call","call_id":"c1","name":"shell_command","arguments":"{\"command\":\"cargo test\"}"}}
{"type":"response_item","timestamp":"2026-12-22T06:00:02Z","payload":{"type":"function_call_output","call_id":"c1","output":"Exit code: 1\nOutput:\nfailed"}}
{"type":"event_msg","timestamp":"2026-12-22T06:00:02Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"c1","command":"cargo test","status":"failed"}}}"#;
    let found = parse_inventory(InventoryAgent::Codex, log).commands;
    assert_eq!((found.count, found.failed), (1, 1));
}
