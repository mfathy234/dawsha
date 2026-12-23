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

#[test]
fn skill_markdown_reads_count_as_skill_use_for_windows_and_arabic_paths() {
    let log = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"read-1","name":"Read","input":{"file_path":"C:\\Users\\tuy\\.agents\\skills\\rust-patterns\\SKILL.md"}},{"type":"tool_use","id":"read-2","name":"Read","input":{"file_path":"C:\\work\\مهارة\\SKILL.md"}}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.skills.len(), 2);
    assert!(inventory
        .skills
        .iter()
        .any(|skill| skill.name == "rust-patterns" && skill.uses == 1));
    assert!(inventory
        .skills
        .iter()
        .any(|skill| skill.name == "مهارة" && skill.uses == 1));

    let codex = r#"{"type":"response_item","payload":{"type":"function_call","name":"read_file","arguments":{"file_path":"C:\\work\\guide\\SKILL.md"}}}"#;
    let inventory = parse_inventory(InventoryAgent::Codex, codex);
    assert_eq!(inventory.skills[0].name, "guide");
    assert!(inventory.files_read.is_empty());
}

#[test]
fn claude_connector_failures_are_matched_to_their_calls() {
    let log = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"failed-call","name":"mcp__github__search","input":{"repo":"org/app"}},{"type":"tool_use","id":"ok-call","name":"mcp__github__list","input":{}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"failed-call","is_error":true,"content":"unavailable"},{"type":"tool_result","tool_use_id":"ok-call","content":"done"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.connectors[0].calls, 2);
    assert_eq!(inventory.connectors[0].failed, 1);
    assert_eq!(inventory.totals().connector_calls, 2);
    assert_eq!(inventory.connectors[0].recent[0].tool, "search");
    assert_eq!(inventory.connectors[0].recent[0].summary, "app");
    assert!(inventory.connectors[0].recent[0].failed);
}

#[test]
fn only_a_confirmed_claude_slash_skill_is_counted() {
    let log = r#"{"type":"user","message":{"content":"<command-name>/model</command-name>"}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Changed model"}]}}
{"type":"user","message":{"content":"<command-name>/document-skills:pdf</command-name>"}}
{"type":"user","isMeta":true,"message":{"content":[{"type":"text","text":"Base directory for this skill: C:\\skills\\pdf\n\nSkill contents"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.skills.len(), 1);
    assert_eq!(inventory.skills[0].name, "document-skills:pdf");
}

#[test]
fn claude_failed_servers_clear_only_after_a_later_successful_connector_call() {
    let log = r#"{"type":"assistant","timestamp":"2026-12-22T05:59:59Z","message":{"content":[{"type":"tool_use","id":"before","name":"mcp__github__search","input":{}}]}}
{"type":"attachment","timestamp":"2026-12-22T06:00:00Z","attachment":{"type":"deferred_tools_delta","failedMcpServers":[{"name":"github","error":"Connection timed out"}]}}
{"type":"user","timestamp":"2026-12-22T06:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"before","content":"ok"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.failed_servers.len(), 1);
    assert_eq!(inventory.failed_servers[0].name, "github");
    assert_eq!(inventory.failed_servers[0].error, "Connection timed out");

    let recovered = format!(
        "{log}\n{{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:03Z\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"after\",\"name\":\"mcp__github__list\",\"input\":{{}}}}]}}}}\n{{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:04Z\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"after\",\"content\":\"ok\"}}]}}}}"
    );
    assert!(parse_inventory(InventoryAgent::Claude, &recovered)
        .failed_servers
        .is_empty());
}

#[test]
fn pull_request_title_and_state_follow_connector_actions() {
    let log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"create","name":"mcp__github__create_pull_request","input":{"title":"Fix the parser","owner":"org","repo":"app"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"create","content":"Opened https://github.com/org/app/pull/42"}]}}
{"type":"assistant","timestamp":"2026-12-22T06:00:02Z","message":{"content":[{"type":"tool_use","id":"merge","name":"mcp__github__merge_pull_request","input":{"url":"https://github.com/org/app/pull/42"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"merge","content":"Merged"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.pulls.len(), 1);
    assert_eq!(inventory.pulls[0].title, "Fix the parser");
    assert_eq!(inventory.pulls[0].state, "merged");
}

#[test]
fn codex_pull_connector_create_preserves_its_title() {
    let log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:00:00Z","payload":{"type":"item_completed","item":{"type":"McpToolCall","server":"github","tool":"create_pull_request","arguments":{"title":"Add status page"},"status":"completed","result":{"content":[{"text":"Created https://github.com/org/app/pull/9"}]}}}}"#;
    let inventory = parse_inventory(InventoryAgent::Codex, log);
    assert_eq!(inventory.pulls.len(), 1);
    assert_eq!(inventory.pulls[0].title, "Add status page");
    assert_eq!(inventory.pulls[0].state, "opened");
}

#[test]
fn shell_pull_request_commands_keep_create_action_and_title() {
    let claude_log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"pr-1","name":"Bash","input":{"command":"gh pr create --title \"Add a page\""}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:10Z","message":{"content":[{"type":"tool_result","tool_use_id":"pr-1","content":"https://github.com/acme/app/pull/44"}]}}"#;
    let claude = parse_inventory(InventoryAgent::Claude, claude_log);
    assert_eq!(claude.pulls.len(), 1);
    assert_eq!(claude.pulls[0].state, "opened");
    assert_eq!(claude.pulls[0].title, "Add a page");

    let codex_log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:01:00Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"gh pr create --title \"Add Codex page\"","aggregated_output":"https://github.com/acme/app/pull/45","duration_ms":3000,"exit_code":0}}}"#;
    let codex = parse_inventory(InventoryAgent::Codex, codex_log);
    assert_eq!(codex.pulls.len(), 1);
    assert_eq!(codex.pulls[0].state, "opened");
    assert_eq!(codex.pulls[0].title, "Add Codex page");
}

#[test]
fn number_only_pull_commands_keep_host_action_and_working_folder() {
    let log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","cwd":"C:\\repo","message":{"content":[{"type":"tool_use","id":"pr-1","name":"Bash","input":{"command":"gh pr merge 37"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:10Z","message":{"content":[{"type":"tool_result","tool_use_id":"pr-1","content":"Merged pull request #37"}]}}"#;
    let inventory = parse_inventory(InventoryAgent::Claude, log);
    assert_eq!(inventory.pull_commands.len(), 1);
    assert_eq!(inventory.pull_commands[0].host, "github");
    assert_eq!(inventory.pull_commands[0].action, "merged");
    assert_eq!(inventory.pull_commands[0].number, 37);
    assert_eq!(inventory.pull_commands[0].cwd, "C:\\repo");
    let codex_log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:01:00Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"az repos pr update --id 42 --status abandoned","cwd":"C:\\azure","duration_ms":2000,"exit_code":0}}}"#;
    let codex = parse_inventory(InventoryAgent::Codex, codex_log);
    assert_eq!(codex.pull_commands.len(), 1);
    assert_eq!(codex.pull_commands[0].host, "azure");
    assert_eq!(codex.pull_commands[0].action, "closed");
    assert_eq!(codex.pull_commands[0].number, 42);
}

#[test]
fn command_inventory_tracks_recent_runs_and_failures_for_both_agents() {
    let claude_log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"cmd-1","name":"Bash","input":{"command":"cargo test","description":"Run the tests"}},{"type":"tool_use","id":"cmd-2","name":"Bash","input":{"command":"cargo fmt"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:10Z","message":{"content":[{"type":"tool_result","tool_use_id":"cmd-1","is_error":true,"content":"failed"},{"type":"tool_result","tool_use_id":"cmd-2","content":"done"}]}}"#;
    let claude = parse_inventory(InventoryAgent::Claude, claude_log);
    assert_eq!(claude.commands.count, 2);
    assert_eq!(claude.commands.failed, 1);
    assert_eq!(claude.commands.recent[0].text, "cargo fmt");
    assert_eq!(claude.commands.recent[1].description, "Run the tests");
    assert!(claude.commands.recent[1].failed);

    let codex_log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:01:00Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"cmd-3","command":"cargo test","duration_ms":2000,"exit_code":1,"status":"failed"}}}"#;
    let codex = parse_inventory(InventoryAgent::Codex, codex_log);
    assert_eq!(codex.commands.count, 1);
    assert_eq!(codex.commands.failed, 1);
    assert!(codex.commands.recent[0].failed);
}

#[test]
fn command_windows_cover_claude_tool_calls_and_codex_finished_commands() {
    let claude_log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"shell-1","name":"Bash","input":{"command":"python generate.py"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:10Z","message":{"content":[{"type":"tool_result","tool_use_id":"shell-1","content":"done"}]}}"#;
    let claude = parse_inventory(InventoryAgent::Claude, claude_log);
    assert_eq!(claude.command_windows.len(), 1);
    assert!(claude.command_windows[0].started_at_ms < claude.command_windows[0].ended_at_ms);
    let codex_log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:00:30Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","duration_ms":5000,"status":"completed"}}}"#;
    let codex = parse_inventory(InventoryAgent::Codex, codex_log);
    assert_eq!(codex.command_windows.len(), 1);
    assert_eq!(
        codex.command_windows[0].ended_at_ms - codex.command_windows[0].started_at_ms,
        5000
    );
}

#[test]
fn git_commit_activity_keeps_claude_sha_and_codex_time_fallback() {
    let claude_log = r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","cwd":"C:\\repo","message":{"content":[{"type":"tool_use","id":"commit-1","name":"Bash","input":{"command":"git commit -m change"}}]}}
{"type":"user","timestamp":"2026-12-22T06:00:05Z","toolUseResult":{"gitOperation":{"commit":{"sha":"abcd1234"}}},"message":{"content":[{"type":"tool_result","tool_use_id":"commit-1","content":"ok"}]}}"#;
    let claude = parse_inventory(InventoryAgent::Claude, claude_log);
    assert_eq!(claude.commits.len(), 1);
    assert_eq!(claude.commits[0].cwd, "C:\\repo");
    assert_eq!(claude.commits[0].sha, "abcd1234");
    assert_eq!(claude.command_windows[0].cwd, "C:\\repo");

    let codex_log = r#"{"type":"event_msg","timestamp":"2026-12-22T06:01:00Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"git commit -m change","cwd":"C:\\repo","duration_ms":3000,"exit_code":0}}}"#;
    let codex = parse_inventory(InventoryAgent::Codex, codex_log);
    assert_eq!(codex.commits.len(), 1);
    assert_eq!(codex.commits[0].cwd, "C:\\repo");
    assert!(codex.commits[0].sha.is_empty());
    assert_eq!(
        codex.commits[0].at_ms,
        codex.command_windows[0].started_at_ms
    );
}
