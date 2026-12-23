use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const ID: &str = "11111111-1111-4111-8111-111111111111";
const ROLLOUT_ID: &str = "019bbbbb-0000-7000-8000-000000000042";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-sessions-adapt-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_at(path: &Path, text: &str, minutes_ago: u64) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    fs::write(path, text).expect("write");
    let when = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(when)
        .expect("time");
}

fn claude_line(title: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({"type": "user", "timestamp": "2026-10-08T09:00:00.000Z", "message": {"content": title}})
    )
}

fn request(agent: LogAgent, session_id: Option<&str>, folder: &str) -> LogRequest {
    LogRequest {
        agent,
        session_id: session_id.map(str::to_string),
        folder: folder.into(),
        version: None,
    }
}

fn homes(root: &Path) -> SessionHomes {
    SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    }
}

#[test]
fn log_locator_finds_a_claude_session_by_id_and_rejects_bad_ids() {
    let root = temp("claude");
    let folder = "C:\\work\\acme-web";
    let path = root
        .join("claude")
        .join("C--work-acme-web")
        .join(format!("{ID}.jsonl"));
    write_at(&path, &claude_line("Add dark mode"), 1);
    let mut locate = log_locator(homes(&root));
    assert_eq!(
        locate(&request(LogAgent::Claude, Some(ID), folder)),
        Some(path)
    );
    assert_eq!(
        locate(&request(LogAgent::Claude, Some("../secret"), folder)),
        None
    );
    assert_eq!(
        locate(&request(
            LogAgent::Claude,
            Some("99999999-1111-4111-8111-111111111111"),
            folder
        )),
        None
    );
}

#[test]
fn log_locator_finds_a_codex_rollout_and_an_antigravity_transcript_by_id() {
    let root = temp("codex-agy");
    let rollout = root
        .join("codex")
        .join("sessions")
        .join("2026")
        .join("10")
        .join("08")
        .join(format!("rollout-2026-10-08T12-00-00-{ROLLOUT_ID}.jsonl"));
    write_at(&rollout, "{}\n", 1);
    let transcript = root
        .join("agy")
        .join("brain")
        .join("conv-1")
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    write_at(&transcript, "{}\n", 1);
    let mut locate = log_locator(homes(&root));
    assert_eq!(
        locate(&request(LogAgent::Codex, Some(ROLLOUT_ID), "C:\\x")),
        Some(rollout)
    );
    assert_eq!(
        locate(&request(LogAgent::Agy, Some("conv-1"), "C:\\x")),
        Some(transcript)
    );
    assert_eq!(
        locate(&request(LogAgent::Agy, Some("../conv"), "C:\\x")),
        None
    );
}
