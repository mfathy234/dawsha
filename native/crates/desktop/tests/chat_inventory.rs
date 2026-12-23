//! Tests the In this chat session inventory reader with isolated agent homes.

use dawsha_desktop::app::inventory_service::read_inventory;
use dawsha_sessions::SessionHomes;
use std::io::Write;
use std::process::Command;

#[test]
fn reads_appended_session_records_and_confined_claude_helper_transcripts() {
    let root = std::env::temp_dir().join(format!("dawsha-inventory-{}", std::process::id()));
    let projects = root.join("claude").join("projects");
    let codex = root.join("codex");
    let agy = root.join("agy");
    let _ = std::fs::remove_dir_all(&root);
    let folder = "C:\\work";
    let project = projects.join(dawsha_agents::claude::project_slug(folder));
    std::fs::create_dir_all(&project).expect("create temp project");
    let id = "12345678-1234-1234-1234-123456789abc";
    let log = project.join(format!("{id}.jsonl"));
    std::fs::write(
        &log,
        format!(
            "{}\n",
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"skill-1","name":"Skill","input":{"skill":"rust-patterns"}},{"type":"tool_use","id":"read-skill","name":"Read","input":{"file_path":"C:\\Users\\tuy\\.agents\\skills\\worktree\\SKILL.md"}}]}}"#
        ),
    )
    .expect("write first record");
    let helper_dir = project.join(id).join("subagents");
    std::fs::create_dir_all(&helper_dir).expect("create temp helper folder");
    std::fs::write(
        helper_dir.join("agent-helper_1.meta.json"),
        r#"{"agentType":"Explore","description":"Inspect project","model":"sonnet","finished":true}"#,
    )
    .expect("write helper metadata");
    std::fs::write(
        helper_dir.join("agent-helper_1.jsonl"),
        "{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:00Z\",\"message\":{\"model\":\"sonnet\",\"usage\":{\"output_tokens\":14},\"content\":[{\"type\":\"text\",\"text\":\"Opened https://github.com/org/app/pull/42\"}]}}\n{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:01Z\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"helper-cmd\",\"name\":\"Bash\",\"input\":{\"command\":\"cargo test\",\"description\":\"Check changes\"}}]}}\n{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:02Z\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"helper-cmd\",\"content\":\"done\"}]}}\n{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:03Z\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Finished\"}],\"stop_reason\":\"end_turn\"}}\n",
    )
    .expect("write helper transcript");
    let homes = SessionHomes {
        claude_projects: projects,
        codex,
        agy,
    };
    let first = read_inventory(Some(&homes), "claude", id, folder).expect("read inventory");
    assert_eq!(first.skills.len(), 2);
    assert!(first.skills.iter().any(|skill| skill.name == "worktree"));
    assert_eq!(first.helpers.len(), 1);
    assert_eq!(first.helpers[0].status, "done");
    assert_eq!(first.helpers[0].tokens, 14);
    assert_eq!(first.commands.count, 1);
    assert_eq!(first.commands.recent[0].text, "cargo test");
    assert!(first.commands.recent[0].by_helper);
    assert!(first
        .pulls
        .iter()
        .any(|pull| pull.url == "https://github.com/org/app/pull/42"));
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .expect("open fixture log");
    file.write_all(
        b"{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"mcp-1\",\"name\":\"mcp__github__search\",\"input\":{}}]}}\n",
    )
    .expect("append record");
    let second =
        read_inventory(Some(&homes), "claude", id, folder).expect("read appended inventory");
    assert_eq!(second.connectors[0].name, "github");
    assert_eq!(second.totals().connector_calls, 1);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_home_and_invalid_session_id_produce_no_inventory() {
    assert!(read_inventory(None, "claude", "not-a-session", "C:\\work")
        .expect("missing home is empty")
        .plan
        .is_empty());
    let root = std::env::temp_dir().join(format!("dawsha-inventory-empty-{}", std::process::id()));
    let homes = SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    assert!(
        read_inventory(Some(&homes), "claude", "../outside", "C:\\work")
            .expect("invalid id is not resolved")
            .plan
            .is_empty()
    );
}

#[test]
fn codex_inventory_reads_only_rollouts_spawned_by_the_focused_thread() {
    let root = std::env::temp_dir().join(format!("dawsha-codex-inventory-{}", std::process::id()));
    let sessions = root.join("codex").join("sessions");
    let _ = std::fs::remove_dir_all(&root);
    let day = sessions.join("2026").join("12").join("22");
    std::fs::create_dir_all(&day).expect("create temp Codex session folder");
    let parent = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    let child = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    std::fs::write(
        day.join(format!("rollout-2026-12-22T06-00-00-{parent}.jsonl")),
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{parent}\",\"cwd\":\"C:\\\\work\",\"timestamp\":\"2026-12-22T06:00:00Z\",\"originator\":\"codex_cli\"}}}}\n"
        ),
    )
    .expect("write parent rollout");
    std::fs::write(
        day.join(format!("rollout-2026-12-22T06-00-01-{child}.jsonl")),
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{child}\",\"cwd\":\"C:\\\\work\",\"timestamp\":\"2026-12-22T06:00:01Z\",\"source\":{{\"subagent\":{{\"thread_spawn\":{{\"parent_thread_id\":\"{parent}\",\"agent_path\":\"reviewer\",\"agent_role\":\"review\"}}}}}}}}}}\n{{\"timestamp\":\"2026-12-22T06:00:02Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_complete\",\"last_agent_message\":\"Finished\"}}}}\n"
        ),
    )
    .expect("write child rollout");
    let homes = SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let inventory =
        read_inventory(Some(&homes), "codex", parent, "C:\\work").expect("read Codex inventory");
    assert_eq!(inventory.helpers.len(), 1);
    assert_eq!(inventory.helpers[0].id, child);
    assert_eq!(inventory.helpers[0].label, "reviewer");
    assert_eq!(inventory.helpers[0].status, "done");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn session_commit_file_reaches_the_inventory_reader() {
    let root = std::env::temp_dir().join(format!("dawsha-inventory-commit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("repo");
    let projects = root.join("claude").join("projects");
    let folder = repo.to_string_lossy().into_owned();
    std::fs::create_dir_all(&repo).expect("create temporary repository");
    assert!(matches!(
        Command::new("git").arg("init").arg("-q").arg(&repo).status(),
        Ok(status) if status.success()
    ));
    assert!(
        matches!(git(&repo, &["config", "user.name", "Dawsha Test"]), Ok(status) if status.success())
    );
    assert!(
        matches!(git(&repo, &["config", "user.email", "test@example.invalid"]), Ok(status) if status.success())
    );
    std::fs::write(repo.join("committed.txt"), "created by session")
        .expect("write committed output");
    assert!(matches!(git(&repo, &["add", "committed.txt"]), Ok(status) if status.success()));
    assert!(
        matches!(git(&repo, &["commit", "-qm", "session output"]), Ok(status) if status.success())
    );
    assert!(matches!(
        git(&repo, &["remote", "add", "origin", "https://github.com/acme/app.git"]),
        Ok(status) if status.success()
    ));
    let azure_repo = root.join("azure");
    std::fs::create_dir_all(&azure_repo).expect("create Azure repository folder");
    assert!(matches!(
        Command::new("git").arg("init").arg("-q").arg(&azure_repo).status(),
        Ok(status) if status.success()
    ));
    assert!(matches!(
        git(&azure_repo, &["remote", "add", "origin", "ssh://git@ssh.dev.azure.com/v3/myorg/myproject/myrepo"]),
        Ok(status) if status.success()
    ));
    let sha = git_output(&repo, &["rev-parse", "HEAD"]).expect("read commit id");

    let project = projects.join(dawsha_agents::claude::project_slug(&folder));
    std::fs::create_dir_all(&project).expect("create temporary Claude project");
    let id = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    let log = project.join(format!("{id}.jsonl"));
    std::fs::write(
        &log,
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:00Z\",\"cwd\":{folder_json},\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"commit-1\",\"name\":\"Bash\",\"input\":{{\"command\":\"git commit -m output\"}}}}]}}}}\n{{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:10Z\",\"toolUseResult\":{{\"gitOperation\":{{\"commit\":{{\"sha\":\"{sha}\"}}}}}},\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"commit-1\",\"content\":\"created\"}}]}}}}\n{{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:20Z\",\"cwd\":{folder_json},\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"pull-1\",\"name\":\"Bash\",\"input\":{{\"command\":\"gh pr merge 37\"}}}}]}}}}\n{{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:30Z\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"pull-1\",\"content\":\"Merged pull request #37\"}}]}}}}\n{{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:00:40Z\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"azure-1\",\"name\":\"Bash\",\"input\":{{\"workdir\":{azure_json},\"command\":\"az repos pr update --id 19 --status completed\"}}}}]}}}}\n{{\"type\":\"user\",\"timestamp\":\"2026-12-22T06:00:50Z\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"azure-1\",\"content\":\"completed\"}}]}}}}\n",
            folder_json = serde_json::to_string(&folder).expect("encode folder"),
            azure_json = serde_json::to_string(&azure_repo.to_string_lossy()).expect("encode Azure folder")
        ),
    )
    .expect("write session log");
    let homes = SessionHomes {
        claude_projects: projects,
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let inventory = read_inventory(Some(&homes), "claude", id, &folder).expect("read inventory");
    assert!(inventory
        .generated_files
        .iter()
        .any(|file| file.created && file.path.ends_with("committed.txt")));
    assert!(inventory.pulls.iter().any(|pull| {
        pull.url == "https://github.com/acme/app/pull/37" && pull.state == "merged"
    }));
    assert!(inventory.pulls.iter().any(|pull| {
        pull.url == "https://dev.azure.com/myorg/myproject/_git/myrepo/pullrequest/19"
            && pull.state == "merged"
    }));
    let _ = std::fs::remove_dir_all(root);
}

fn git(root: &std::path::Path, args: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    Command::new("git").arg("-C").arg(root).args(args).status()
}

fn git_output(root: &std::path::Path, args: &[&str]) -> std::io::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("Git command could not finish."));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
