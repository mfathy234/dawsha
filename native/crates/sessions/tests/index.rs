use dawsha_agents::scan::Agent;
use dawsha_sessions::{
    list_all_sessions, list_session_sources, Project, ResumeQuery, ResumeSession, SessionHomes,
};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const CLAUDE_LAST_ACTIVITY_MS: i64 = 1_791_450_000_000;
const LONG_AGO_MINUTES: u64 = 1_500;

struct World {
    homes: SessionHomes,
    projects: Vec<Project>,
    folders: [(&'static str, &'static str); 3],
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-sessions-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn uuid(n: u64) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn lines(values: &[serde_json::Value]) -> String {
    values.iter().map(|v| format!("{v}\n")).collect()
}

fn age(path: &Path, minutes_ago: u64) {
    let when = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
    let file = File::options().write(true).open(path).expect("open");
    file.set_modified(when).expect("set time");
}

fn world(name: &str) -> World {
    let root = temp(name);
    let folders = [
        ("web", "C:\\work\\acme-web"),
        ("api", "C:\\work\\billing-api"),
        ("site", "C:\\work\\docs-site"),
    ];
    let projects = vec![
        Project {
            id: "web".into(),
            name: "acme-web".into(),
            folder: folders[0].1.into(),
        },
        Project {
            id: "api".into(),
            name: "billing-api".into(),
            folder: folders[1].1.into(),
        },
        Project {
            id: "site".into(),
            name: "docs-site".into(),
            folder: folders[2].1.into(),
        },
    ];
    let homes = SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    World {
        homes,
        projects,
        folders,
    }
}

fn folder_of(w: &World, key: &str) -> String {
    w.folders
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, f)| f.to_string())
        .unwrap_or_default()
}

fn claude_session(w: &World, key: &str, n: u64, title: &str, minutes_ago: u64) -> PathBuf {
    let slug: String = folder_of(w, key)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = w.homes.claude_projects.join(slug);
    fs::create_dir_all(&dir).expect("dirs");
    let path = dir.join(format!("{}.jsonl", uuid(n)));
    fs::write(
        &path,
        lines(&[
            serde_json::json!({"type": "user", "timestamp": "2026-10-08T09:00:00.000Z", "message": {"content": format!("Prompt for {title}")}}),
            serde_json::json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [{"type": "text", "text": format!("Reply for {title}")}]}}),
            serde_json::json!({"type": "ai-title", "aiTitle": title}),
        ]),
    )
    .expect("write");
    age(&path, minutes_ago);
    path
}

fn codex_session(w: &World, n: u64, cwd: &str, name: &str, minutes_ago: u64) -> PathBuf {
    let dir = w
        .homes
        .codex
        .join("sessions")
        .join("2026")
        .join("10")
        .join("08");
    fs::create_dir_all(&dir).expect("dirs");
    let id = format!("019aaaaa-0000-7000-8000-{n:012}");
    let path = dir.join(format!("rollout-2026-10-08T12-00-00-{id}.jsonl"));
    fs::write(
        &path,
        lines(&[
            serde_json::json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd, "timestamp": "2026-10-08T12:00:00.000Z"}}),
            serde_json::json!({"type": "event_msg", "payload": {"type": "user_message", "message": "Fix the flaky login test"}}),
            serde_json::json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "Replaced the sleep."}}),
        ]),
    )
    .expect("write");
    let index = w.homes.codex.join("session_index.jsonl");
    let mut text = fs::read_to_string(&index).unwrap_or_default();
    text.push_str(&format!(
        "{}\n",
        serde_json::json!({"id": id, "thread_name": name})
    ));
    fs::write(&index, text).expect("index");
    age(&path, minutes_ago);
    path
}

fn titles(sessions: &[ResumeSession]) -> Vec<&str> {
    sessions.iter().map(|s| s.title.as_str()).collect()
}

#[test]
fn dashboard_sources_are_uncapped_since_a_date_and_carry_branch_and_activity() {
    let w = world("uncapped");
    for n in 1..=405 {
        claude_session(&w, "web", n, &format!("Item {n}"), 1);
    }
    let now = i64::try_from(
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(0);
    let sources = list_session_sources(
        &w.projects,
        &ResumeQuery::default(),
        &w.homes,
        Some(now - 3_600_000),
    );
    assert_eq!(sources.len(), 405);
    assert_eq!(sources[0].session.work_branch, None);
    assert_eq!(sources[0].session.last_activity_at, CLAUDE_LAST_ACTIVITY_MS);
}

#[test]
fn agents_merge_across_projects_newest_first_with_details() {
    let w = world("merge");
    claude_session(&w, "web", 1, "Add dark mode toggle", 12);
    claude_session(&w, "api", 2, "Refactor invoice export", 180);
    codex_session(&w, 3, &folder_of(&w, "api"), "Fix flaky login test", 60);
    claude_session(&w, "site", 5, "Rewrite the start guide", LONG_AGO_MINUTES);
    codex_session(&w, 4, "C:\\somewhere\\else", "Not a project", 5);

    let sessions = list_all_sessions(&w.projects, &ResumeQuery::default(), &w.homes);
    assert_eq!(
        titles(&sessions),
        [
            "Add dark mode toggle",
            "Fix flaky login test",
            "Refactor invoice export",
            "Rewrite the start guide"
        ]
    );
    let pairs: Vec<(Agent, &str)> = sessions
        .iter()
        .map(|s| (s.agent, s.project_id.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            (Agent::Claude, "web"),
            (Agent::Codex, "api"),
            (Agent::Claude, "api"),
            (Agent::Claude, "site")
        ]
    );
    assert_eq!(sessions[0].model.as_deref(), Some("Opus"));
    assert_eq!(sessions[0].message_count, 2);
    assert_eq!(
        sessions[0].first_prompt.as_deref(),
        Some("Prompt for Add dark mode toggle")
    );
    assert_eq!(sessions[1].message_count, 2);
    assert_eq!(
        sessions[1].last_assistant.as_deref(),
        Some("Replaced the sleep.")
    );
    assert_eq!(sessions[3].model.as_deref(), Some("Opus"));
    assert_eq!(
        sessions[3].last_assistant.as_deref(),
        Some("Reply for Rewrite the start guide")
    );
}

#[test]
fn filters_by_project_agent_and_query_and_honours_the_limit() {
    let w = world("filter");
    claude_session(&w, "web", 1, "Add dark mode toggle", 12);
    claude_session(&w, "web", 2, "Investigate slow CI", 4_000);
    codex_session(
        &w,
        3,
        &folder_of(&w, "web"),
        "Migrate to the new router",
        30,
    );
    let list = |query: ResumeQuery| list_all_sessions(&w.projects, &query, &w.homes);

    assert!(list(ResumeQuery {
        project_id: Some("api".into()),
        ..Default::default()
    })
    .is_empty());
    assert_eq!(
        titles(&list(ResumeQuery {
            agent: Some(Agent::Codex),
            ..Default::default()
        })),
        ["Migrate to the new router"]
    );
    assert_eq!(
        titles(&list(ResumeQuery {
            query: Some("slow ci".into()),
            ..Default::default()
        })),
        ["Investigate slow CI"]
    );
    let by_codex = list(ResumeQuery {
        query: Some("acme-web codex".into()),
        ..Default::default()
    });
    assert_eq!(
        by_codex.iter().map(|s| s.agent).collect::<Vec<_>>(),
        [Agent::Codex]
    );
    assert_eq!(
        list(ResumeQuery {
            limit: Some(1),
            ..Default::default()
        })
        .len(),
        1
    );
}

#[test]
fn returns_nothing_when_no_agent_folders_exist() {
    let w = world("empty");
    assert!(list_all_sessions(&w.projects, &ResumeQuery::default(), &w.homes).is_empty());
}

#[test]
fn searches_reply_content_within_the_project_only_when_asked() {
    let w = world("content");
    let path = claude_session(&w, "web", 40, "Fix color theme", 5);
    claude_session(&w, "api", 41, "Fix export", 10);
    fs::write(
        &path,
        lines(&[
            serde_json::json!({"type": "user", "message": {"content": "Fix color theme"}}),
            serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "The rare zebra token was found in the stylesheet."}]}}),
            serde_json::json!({"type": "ai-title", "aiTitle": "Fix color theme"}),
        ]),
    )
    .expect("rewrite");
    let plain = ResumeQuery {
        project_id: Some("web".into()),
        query: Some("rare zebra".into()),
        ..Default::default()
    };
    assert!(list_all_sessions(&w.projects, &plain, &w.homes).is_empty());
    let searching = ResumeQuery {
        search_content: true,
        ..plain
    };
    let found = list_all_sessions(&w.projects, &searching, &w.homes);
    assert_eq!(found.len(), 1);
    assert!(found[0]
        .match_excerpt
        .as_deref()
        .is_some_and(|e| e.contains("rare zebra token")));
}
