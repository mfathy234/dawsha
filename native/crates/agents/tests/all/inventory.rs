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
{"type":"response_item","payload":{"type":"function_call_output","output":"https://dev.azure.com/org/project/_git/repo/pullrequest/9"}}"#;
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
