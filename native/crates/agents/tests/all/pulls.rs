//! Only pull requests a session really dealt with are listed.

use dawsha_agents::inventory::{parse_inventory, InventoryAgent};
use serde_json::{json, Value};

fn said(text: &str) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-12-22T06:00:00Z",
        "message": { "content": [{ "type": "text", "text": text }] } })
}

fn typed(text: &str) -> Value {
    json!({ "type": "user", "message": { "content": text } })
}

fn ran(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "assistant", "cwd": "C:\\work\\app",
        "message": { "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
}

fn answered(id: &str, content: Value) -> Value {
    json!({ "type": "user",
        "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "content": content }] } })
}

fn bash(id: &str, command: &str, output: &str) -> [Value; 2] {
    [
        ran(id, "Bash", json!({ "command": command })),
        answered(id, json!(output)),
    ]
}

fn log(records: &[Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn links(records: &[Value]) -> Vec<(String, String)> {
    parse_inventory(InventoryAgent::Claude, &log(records))
        .pulls
        .into_iter()
        .map(|pull| (pull.url, pull.state))
        .collect()
}

#[test]
fn links_in_code_files_search_results_and_pasted_text_are_not_pull_requests() {
    let fake = "https://github.com/org/app/pull/42";
    let code = format!("let url = \"{fake}\\\"; // {{}} #{{}}");
    let mut records = vec![
        ran(
            "w",
            "Write",
            json!({ "file_path": "C:\\work\\a.rs", "content": code }),
        ),
        answered("w", json!("ok")),
        answered("r", json!([{ "type": "text", "text": fake }])),
        said(&format!("For example:\n```\n{fake}\n```\nor `{fake}`.")),
        said("It skips \"https://github.com/acme/app/pull/4\\\" and https://github.com/{}/{}/pull/{}"),
        typed(&format!("fix this test: assert_eq!(url, \"{fake}\");")),
        json!({ "type": "user", "isCompactSummary": true,
            "message": { "content": format!("Summary mentions {fake}") } }),
        json!({ "type": "user", "isSidechain": true,
            "message": { "content": format!("Review {fake}") } }),
    ];
    records.extend(bash("g", "grep -rn pull tests", fake));
    records.extend(bash(
        "e",
        &format!("echo 'gh pr merge 5' && cat <<EOF\ngh pr view {fake}\nEOF"),
        fake,
    ));
    assert_eq!(links(&records), []);
}

#[test]
fn commands_connectors_and_sentences_list_each_pull_request_once_with_its_state() {
    let mut records = vec![
        typed("please look at https://github.com/Acme/App/pull/7."),
        said("Done: **https://github.com/acme/app/pull/7/files** and [it](https://dev.azure.com/o/p%20q/_git/r/pullrequest/9)."),
    ];
    records.extend(bash(
        "c",
        "git push -u origin x && gh pr create --title \"Add it\" --body 'see https://github.com/a/b/pull/1'",
        "remote: https://github.com/acme/app/pull/new/x\nhttps://github.com/acme/app/pull/8\n",
    ));
    records.extend(bash("m", "gh pr merge 8 -R acme/app --squash", "done"));
    records.push(ran(
        "t",
        "mcp__github__create_pull_request",
        json!({ "owner": "acme", "repo": "app", "title": "From a tool" }),
    ));
    records.push(answered(
        "t",
        json!([{ "type": "text", "text": "{\"html_url\":\"https://github.com/acme/app/pull/10\"}" }]),
    ));
    records.push(ran("l", "mcp__github__list_pull_requests", json!({})));
    records.push(answered("l", json!("https://github.com/acme/app/pull/11")));
    let mut found = links(&records);
    found.sort();
    let row = |url: &str, state: &str| (url.to_string(), state.to_string());
    assert_eq!(
        found,
        [
            row("https://dev.azure.com/o/p%20q/_git/r/pullrequest/9", "seen"),
            row("https://github.com/Acme/App/pull/7", "seen"),
            row("https://github.com/acme/app/pull/10", "opened"),
            row("https://github.com/acme/app/pull/8", "merged"),
        ]
    );
}

#[test]
fn a_number_only_command_waits_for_the_remote_of_its_folder() {
    let records = [
        bash("v", "cd /c/other && gh pr view 3", "title: x"),
        bash("k", "gh pr checks 3", "all passed"),
        bash("k2", "gh pr checks 3", "all passed"),
    ]
    .concat();
    let found = parse_inventory(InventoryAgent::Claude, &log(&records));
    assert!(found.pulls.is_empty());
    let waiting: Vec<_> = found
        .pull_commands
        .iter()
        .map(|call| (call.cwd.as_str(), call.number))
        .collect();
    assert_eq!(waiting.len(), 2);
    assert!(waiting.contains(&("C:/other", 3)));
    assert!(waiting.contains(&("C:\\work\\app", 3)));
}

#[test]
fn a_number_and_a_repository_kept_in_variables_are_followed() {
    let command = "N=82; R=\"-R acme/app\"\ngh pr merge $N $R --squash; gh pr view $M";
    let records = bash("m", command, "merged");
    let found = parse_inventory(InventoryAgent::Claude, &log(&records));
    let rows: Vec<_> = found
        .pulls
        .iter()
        .map(|pull| (pull.url.as_str(), pull.state.as_str()))
        .collect();
    assert_eq!(rows, [("https://github.com/acme/app/pull/82", "merged")]);
}

#[test]
fn a_request_opened_and_merged_by_one_command_is_merged() {
    let command =
        "N=$(gh pr create --title x | tail -1 | grep -o '[0-9]*$'); gh pr merge $N --squash";
    let out = "https://github.com/acme/app/pull/82\nMERGED";
    let found = parse_inventory(InventoryAgent::Claude, &log(&bash("m", command, out)));
    let states: Vec<_> = found.pulls.iter().map(|pull| pull.state.as_str()).collect();
    assert_eq!(states, ["merged"]);
}
