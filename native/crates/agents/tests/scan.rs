use dawsha_agents::scan::{agy_sessions, claude_sessions, codex_sessions, resume_args, Agent};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-scan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn touch(path: &std::path::Path, text: &str, age_secs: u64) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("write");
    let when = SystemTime::now() - Duration::from_secs(age_secs);
    let file = std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open");
    file.set_modified(when).expect("set time");
}

fn prompt(text: &str) -> String {
    serde_json::json!({"type": "user", "message": {"content": text}}).to_string()
}

const A: &str = "11111111-1111-1111-1111-111111111111";
const B: &str = "22222222-2222-2222-2222-222222222222";
const C: &str = "33333333-3333-3333-3333-333333333333";

#[test]
fn claude_sessions_for_a_folder_newest_first() {
    let projects = temp("claude");
    let slug = projects.join("C--Work-app");
    touch(&slug.join(format!("{A}.jsonl")), &prompt("older work"), 300);
    touch(&slug.join(format!("{B}.jsonl")), &prompt("newer work"), 10);
    touch(
        &slug.join(format!("{C}.jsonl")),
        "{\"type\":\"summary\"}",
        5,
    );
    touch(&slug.join("notes.txt"), "x", 1);
    touch(
        &projects.join("C--Other").join(format!("{C}.jsonl")),
        &prompt("other folder"),
        1,
    );

    let found = claude_sessions(&projects, "C:\\Work\\app", 10);
    let titles: Vec<&str> = found.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["newer work", "older work"],
        "untitled sessions and other folders are left out"
    );
    assert_eq!(found[0].id, B);
    assert_eq!(found[0].agent, Agent::Claude);
    assert_eq!(claude_sessions(&projects, "C:\\Work\\app", 1).len(), 1);
    assert!(claude_sessions(&projects, "C:\\Nowhere", 10).is_empty());
    let _ = std::fs::remove_dir_all(&projects);
}

#[test]
fn big_claude_files_take_titles_from_the_tail() {
    let projects = temp("claude-big");
    let file = projects.join("C--W").join(format!("{A}.jsonl"));
    let filler = format!("{}\n", "{\"type\":\"progress\",\"text\":\"..........\"}").repeat(4000);
    let text = format!(
        "{}\n{filler}{{\"type\":\"ai-title\",\"aiTitle\":\"Named late\"}}\n",
        prompt("first")
    );
    touch(&file, &text, 1);
    let found = claude_sessions(&projects, "C:\\W", 5);
    assert_eq!(found.first().map(|s| s.title.as_str()), Some("Named late"));
    let _ = std::fs::remove_dir_all(&projects);
}

fn rollout(id: &str, cwd: &str, extra: serde_json::Value) -> String {
    let mut payload = serde_json::json!({"id": id, "cwd": cwd, "timestamp": "2026-12-01T10:00:00Z", "originator": "codex_cli_rs", "source": "cli"});
    if let (Some(p), Some(e)) = (payload.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    format!(
        "{}\n{{\"type\":\"response_item\"}}\n",
        serde_json::json!({"type": "session_meta", "payload": payload})
    )
}

#[test]
fn codex_sessions_for_a_folder_skip_headless_runs() {
    let home = temp("codex");
    let day = home.join("sessions").join("2026").join("12").join("01");
    touch(
        &day.join(format!("rollout-2026-12-01T10-00-00-{A}.jsonl")),
        &rollout(A, "C:\\Work\\app", serde_json::json!({})),
        100,
    );
    touch(
        &day.join(format!("rollout-2026-12-01T11-00-00-{B}.jsonl")),
        &rollout(B, "c:/work/app/", serde_json::json!({})),
        10,
    );
    touch(
        &day.join(format!("rollout-2026-12-01T12-00-00-{C}.jsonl")),
        &rollout(
            C,
            "C:\\Work\\app",
            serde_json::json!({"originator": "codex_exec"}),
        ),
        1,
    );
    touch(
        &home.join("session_index.jsonl"),
        &format!("{{\"id\":\"{A}\",\"thread_name\":\"Fix login\"}}\n"),
        1,
    );

    let found = codex_sessions(&home, "C:\\Work\\app", 10);
    let got: Vec<(&str, &str)> = found
        .iter()
        .map(|s| (s.id.as_str(), s.title.as_str()))
        .collect();
    assert_eq!(got, vec![(B, "Codex session"), (A, "Fix login")]);
    assert!(found.iter().all(|s| s.agent == Agent::Codex));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn resume_arguments_match_each_cli() {
    assert_eq!(
        resume_args(Agent::Claude, A),
        vec!["-r".to_string(), A.to_string()]
    );
    assert_eq!(
        resume_args(Agent::Codex, A),
        vec!["resume".to_string(), A.to_string()]
    );
    assert_eq!(
        resume_args(Agent::Agy, A),
        vec!["-r".to_string(), A.to_string()]
    );
}

#[test]
fn agy_sessions_require_matching_workspace_and_transcript() {
    let home = temp("agy");
    let history = format!(
        "{{\"conversationId\":\"{A}\",\"workspace\":\"c:/work/app/\",\"display\":\"Earlier\",\"timestamp\":1}}\n{{\"conversationId\":\"{B}\",\"workspace\":\"C:\\\\Other\",\"display\":\"Other\"}}\n{{\"conversationId\":\"{C}\",\"workspace\":\"C:\\\\Work\\\\App\",\"display\":\"Newest\\nArabic مرحبًا\"}}\n"
    );
    touch(&home.join("history.jsonl"), &history, 1);
    touch(
        &home
            .join("brain")
            .join(A)
            .join(".system_generated/logs/transcript.jsonl"),
        "{}",
        100,
    );
    touch(
        &home
            .join("brain")
            .join(C)
            .join(".system_generated/logs/transcript.jsonl"),
        "{}",
        5,
    );

    let found = agy_sessions(&home, "C:\\Work\\App", 10);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].id, C);
    assert_eq!(found[0].title, "Newest Arabic مرحبًا");
    assert_eq!(found[0].agent, Agent::Agy);
    assert_eq!(found[1].id, A);
    assert_eq!(agy_sessions(&home, "C:\\Work\\App", 1).len(), 1);
    assert!(agy_sessions(&home, "C:\\Missing", 10).is_empty());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn agy_sessions_missing_history_or_transcript_is_empty() {
    let home = temp("agy-missing");
    assert!(agy_sessions(&home, "C:\\Work", 10).is_empty());
    touch(
        &home.join("history.jsonl"),
        &format!(
            "{{\"conversationId\":\"{A}\",\"workspace\":\"C:\\\\Work\",\"display\":\"Title\"}}"
        ),
        1,
    );
    assert!(agy_sessions(&home, "C:\\Work", 10).is_empty());
    let _ = std::fs::remove_dir_all(&home);
}
