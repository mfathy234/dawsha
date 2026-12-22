//! An unchanged session costs nothing: no parsing, no Git and no process listing.

use super::ChatReader;
use dawsha_sessions::SessionHomes;
use dawsha_winsafe::agent_processes::ProcessSnapshot;
use std::time::{Duration, Instant};

fn no_processes() -> Result<ProcessSnapshot, String> {
    Ok(ProcessSnapshot::default())
}

#[test]
fn an_unchanged_session_does_no_parsing_no_git_and_no_process_listing() {
    let root = std::env::temp_dir().join(format!("dawsha-chat-reader-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let projects = root.join("claude").join("projects");
    let folder = root.join("work").to_string_lossy().into_owned();
    let project = projects.join(dawsha_agents::claude::project_slug(&folder));
    std::fs::create_dir_all(&project).expect("create project");
    let id = "11111111-1111-1111-1111-111111111111";
    std::fs::write(
        project.join(format!("{id}.jsonl")),
        concat!(
            r#"{"type":"assistant","timestamp":"2026-12-22T06:00:00Z","message":{"content":[{"type":"tool_use","id":"c1","name":"Bash","input":{"command":"ls"}}]}}"#,
            "\n",
            r#"{"type":"user","timestamp":"2026-12-22T06:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"c1","content":"ok"}]}}"#,
            "\n",
        ),
    )
    .expect("write session log");
    std::fs::write(
        project.join("22222222-2222-2222-2222-222222222222.jsonl"),
        "{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:00Z\",\"entrypoint\":\"sdk-cli\",\"cwd\":\"C:\\\\work\"}\n",
    )
    .expect("write worker log");
    let homes = SessionHomes {
        claude_projects: projects,
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let data = root.join("data");
    let mut reader = ChatReader {
        list: Some(no_processes),
        ..ChatReader::default()
    };
    let start = Instant::now();
    let mut read = |at: Instant| {
        reader
            .inventory(&homes, "claude", id, &folder, at)
            .expect("read inventory");
        reader
            .workers(&homes, &data, "claude", id, &folder, at)
            .expect("read workers");
        reader.stats
    };
    let first = read(start);
    assert_eq!((first.parses, first.git_runs, first.listings), (1, 1, 1));
    assert_eq!(read(start + Duration::from_secs(60)), first);
    std::fs::remove_dir_all(root).expect("remove temp folder");
}
