//! Published pages, in the shapes the artifact connector answers with.

use dawsha_agents::inventory::{merge_helper, parse_inventory, ArtifactEntry, InventoryAgent};
use serde_json::{json, Value};

const PAGE: &str = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
const LINK: &str = "https://claude.ai/artifact/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";

fn call(id: &str, tool: &str, input: Value, result: Value) -> String {
    let server = if id.starts_with('p') {
        "claude_ai_Claude_Artifacts"
    } else {
        "claude-artifacts"
    };
    let name = format!("mcp__{server}__{tool}");
    let used = json!({ "type": "assistant", "message": { "content": [
        { "type": "tool_use", "id": id, "name": name, "input": input }] } });
    let done = json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": id, "content": result }] } });
    format!("{used}\n{done}\n")
}

fn answer(body: Value) -> Value {
    json!([{ "type": "text", "text": body.to_string() }])
}

fn pages(log: &str) -> Vec<ArtifactEntry> {
    parse_inventory(InventoryAgent::Claude, log).artifacts
}

#[test]
fn a_page_published_and_updated_is_one_row_with_a_link_built_from_its_id() {
    let log = [
        call(
            "a",
            "publish_files",
            json!({ "title": "First", "files": [{ "as": "index.html", "path": "C:\\w\\p.html" }] }),
            answer(json!({ "contract": "0.0.0", "seq": 1, "slug": PAGE, "title": "First" })),
        ),
        call(
            "p",
            "edit_version",
            json!({ "slug": PAGE }),
            json!([
                { "type": "text", "text": "Others wrote part of this page." },
                { "type": "text", "text": json!({ "slug": PAGE, "title": "Second" }).to_string() }
            ]),
        ),
    ]
    .concat();
    let found = pages(&log);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].url, LINK);
    assert_eq!(found[0].title, "Second");
    assert_eq!(found[0].publishes, 2);
    assert_eq!(found[0].file, "C:\\w\\p.html");
}

#[test]
fn made_from_a_type_written_as_a_string_or_failed_pages_are_told_apart() {
    let made = call(
        "a",
        "create_from_type",
        json!({ "slug": "the-type", "title": "Board" }),
        answer(json!({ "authorship_notice": "n", "content": {}, "slug": PAGE, "url": LINK })),
    );
    let again = [
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "b",
            "name": "mcp__claude-artifacts__publish_version", "input": { "slug": PAGE } }] } }),
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result",
            "tool_use_id": "b", "is_error": true, "content": "conflict" }] } }),
    ]
    .map(|record| format!("{record}\n"))
    .concat();
    let found = pages(&[made, again].concat());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Board");
    assert!(found[0].failed);
    let string = call(
        "c",
        "publish_version",
        json!({ "content": "<!DOCTYPE html>" }),
        json!(json!({ "url": LINK }).to_string()),
    );
    assert_eq!(pages(&string)[0].url, LINK);
}

#[test]
fn a_helper_updating_the_sessions_page_keeps_one_row() {
    let publish = |id: &str, title: &str| {
        parse_inventory(
            InventoryAgent::Claude,
            &call(
                id,
                "publish_version",
                json!({ "slug": PAGE }),
                answer(json!({ "slug": PAGE, "title": title })),
            ),
        )
    };
    let mut parent = publish("a", "Mine");
    merge_helper(&mut parent, publish("b", "Theirs"));
    assert_eq!(parent.artifacts.len(), 1);
    assert_eq!(parent.artifacts[0].publishes, 2);
}
