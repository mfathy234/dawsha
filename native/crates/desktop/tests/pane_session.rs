//! Which agent session each agent pane runs: Claude Code by its session files, Codex and Antigravity by folder and start.
//! Every test works in its own folder under the temp folder, never in the real home.

use dawsha_core::ids::SessionId;
use dawsha_desktop::pane::Kind;
use dawsha_desktop::pane_session::{
    match_claude, match_rollouts, parse_claude_file, read_claude_files, resolve, ClaudeFile, Homes,
    Rollout, Term,
};
use std::fs;
use std::path::{Path, PathBuf};

const LAUNCH: i64 = 1_770_000_000_000;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-pane-session-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("make scratch folder");
    dir
}

fn term(id: u64, kind: Kind, cwd: &str, pid: u32, started_at: i64) -> Term {
    Term {
        id: SessionId(id),
        kind,
        cwd: cwd.into(),
        pid,
        started_at,
        session: None,
    }
}

fn claude_file(pid: u32, session: &str, cwd: &str, started_at: i64) -> ClaudeFile {
    ClaudeFile {
        pid,
        session_id: session.into(),
        cwd: cwd.into(),
        started_at: Some(started_at),
        updated_at: Some(started_at),
        proc_start: None,
        interactive: true,
    }
}

#[test]
fn a_claude_pane_takes_the_session_file_of_its_own_process() {
    let mut file = claude_file(1234, "abc", "C:\\Work\\app", LAUNCH + 500);
    file.proc_start = Some(LAUNCH + 500);
    let found = match_claude(
        &[term(1, Kind::Claude, "C:\\Work\\app", 1234, LAUNCH)],
        &[file],
    );
    assert_eq!(found.get(&SessionId(1)).map(String::as_str), Some("abc"));
}

#[test]
fn a_process_that_started_long_after_the_pane_is_not_its_session() {
    let mut file = claude_file(1234, "abc", "C:\\Work\\app", LAUNCH + 100_000);
    file.proc_start = Some(LAUNCH + 100_000);
    let found = match_claude(
        &[term(1, Kind::Claude, "C:\\Work\\app", 1234, LAUNCH)],
        &[file],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_session_file_without_a_process_start_is_judged_by_its_last_update() {
    let mut file = claude_file(9, "late", "C:\\Work\\app", LAUNCH - 60_000);
    file.started_at = None;
    file.updated_at = Some(LAUNCH + 1_000);
    let found = match_claude(
        &[term(2, Kind::Claude, "C:\\Work\\app", 9, LAUNCH)],
        &[file],
    );
    assert_eq!(found.get(&SessionId(2)).map(String::as_str), Some("late"));
}

#[test]
fn a_folder_match_takes_the_session_that_began_nearest_the_launch_and_only_once() {
    let arabic = "C:\\Work\\مشروع";
    let files = [
        claude_file(1, "earlier", arabic, LAUNCH - 3_600_000),
        claude_file(2, "near", arabic, LAUNCH + 2_000),
        claude_file(3, "elsewhere", "C:\\Work\\other", LAUNCH + 1_000),
    ];
    let terms = [
        term(10, Kind::Claude, "c:/work/مشروع/", 0, LAUNCH),
        term(11, Kind::Claude, "C:\\Work\\مشروع", 0, LAUNCH + 60_000),
    ];
    let found = match_claude(&terms, &files);
    assert_eq!(found.get(&SessionId(10)).map(String::as_str), Some("near"));
    assert!(!found.values().any(|v| v == "elsewhere"));
    assert!(found.get(&SessionId(11)).is_none_or(|v| v != "near"));
}

#[test]
fn sessions_that_are_not_interactive_are_never_matched_by_folder() {
    let mut file = claude_file(5, "sdk-run", "C:\\Work\\app", LAUNCH + 1_000);
    file.interactive = false;
    let found = match_claude(
        &[term(4, Kind::Claude, "C:\\Work\\app", 0, LAUNCH)],
        &[file],
    );
    assert!(found.is_empty());
}

#[test]
fn a_pane_with_no_matching_file_gets_no_session() {
    let found = match_claude(
        &[term(7, Kind::Claude, "C:\\Work\\app", 0, LAUNCH)],
        &[claude_file(8, "other", "C:\\Work\\app", LAUNCH - 900_000)],
    );
    assert!(found.is_empty());
}

#[test]
fn session_files_are_read_and_broken_ones_skipped() {
    let dir = scratch("claude-files");
    fs::write(
        dir.join("1234.json"),
        r#"{"pid":1234,"sessionId":"abc","cwd":"C:\\Work\\app","startedAt":1770000000000,"procStart":1770000000100,"kind":"interactive"}"#,
    )
    .expect("write");
    fs::write(dir.join("broken.json"), "{ not json").expect("write");
    fs::write(dir.join("notes.txt"), "{}").expect("write");
    fs::write(dir.join("nopid.json"), r#"{"sessionId":"x","cwd":"C:\\a"}"#).expect("write");
    let files = dawsha_desktop::pane_session::read_claude_files_with(&dir, |_| true);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].session_id, "abc");
    assert_eq!(files[0].proc_start, Some(LAUNCH + 100));
    assert!(files[0].interactive);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn proc_start_as_windows_ticks_text_is_converted_to_unix_milliseconds() {
    let text = r#"{"pid":77,"cwd":"C:\\a","procStart":"134144736000000000"}"#;
    let file = parse_claude_file(text).expect("parses");
    assert_eq!(file.proc_start, Some(1_770_000_000_000));
    assert_eq!(file.session_id, "77", "a missing session id is the pid");
}

#[test]
fn a_missing_claude_folder_matches_nothing() {
    let dir = scratch("claude-missing").join("does-not-exist");
    assert!(read_claude_files(&dir).is_empty());
}

fn codex_meta(id: &str, cwd: &str, started: &str, extra: &str) -> String {
    let cwd = cwd.replace('\\', "\\\\");
    format!(
        r#"{{"timestamp":"{started}","type":"session_meta","payload":{{"id":"{id}","cwd":"{cwd}","timestamp":"{started}"{extra}}}}}"#
    )
}

fn write_rollout(home: &Path, id: &str, first_line: &str) {
    let day = home.join("sessions").join("2026").join("12").join("20");
    fs::create_dir_all(&day).expect("make day folder");
    fs::write(
        day.join(format!("rollout-2026-12-20T10-00-00-{id}.jsonl")),
        format!("{first_line}\n{{}}\n"),
    )
    .expect("write rollout");
}

const CODEX_ID_A: &str = "019a0000-0000-7000-8000-00000000000a";
const CODEX_ID_B: &str = "019a0000-0000-7000-8000-00000000000b";
const CODEX_ID_EXEC: &str = "019a0000-0000-7000-8000-00000000000c";

#[test]
fn a_lone_codex_pane_in_a_folder_takes_the_one_new_session_there() {
    let home = scratch("codex-lone");
    write_rollout(
        &home,
        CODEX_ID_A,
        &codex_meta(
            CODEX_ID_A,
            "C:\\Work\\app",
            "2026-12-20T10:00:05.000Z",
            r#","originator":"codex_tui""#,
        ),
    );
    write_rollout(
        &home,
        CODEX_ID_EXEC,
        &codex_meta(
            CODEX_ID_EXEC,
            "C:\\Work\\app",
            "2026-12-20T10:00:06.000Z",
            r#","originator":"codex_exec""#,
        ),
    );
    let homes = Homes {
        claude_sessions: None,
        codex: Some(home.clone()),
        agy: None,
    };
    let now = 1_797_000_000_000;
    let found = resolve(
        &[term(
            20,
            Kind::Codex,
            "C:/Work/app/",
            0,
            parse("2026-12-20T10:00:00.000Z"),
        )],
        &homes,
        now,
    );
    assert_eq!(found, vec![(SessionId(20), CODEX_ID_A.to_string())]);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn codex_panes_that_share_a_folder_are_not_guessed_and_a_kept_session_stays() {
    let rollouts = [
        Rollout {
            id: "one".into(),
            cwd: "C:\\Work\\app".into(),
            started_at: LAUNCH + 1_000,
            headless: false,
        },
        Rollout {
            id: "two".into(),
            cwd: "C:\\Work\\app".into(),
            started_at: LAUNCH + 2_000,
            headless: false,
        },
    ];
    let shared = [
        term(30, Kind::Codex, "C:\\Work\\app", 0, LAUNCH),
        term(31, Kind::Codex, "C:\\Work\\app", 0, LAUNCH),
    ];
    assert!(match_rollouts(&shared, &rollouts).is_empty());

    let mut kept = term(32, Kind::Codex, "C:\\Work\\app", 0, LAUNCH);
    kept.session = Some("one".into());
    let found = match_rollouts(
        &[
            kept.clone(),
            term(33, Kind::Codex, "C:\\Work\\app", 0, LAUNCH),
        ],
        &rollouts,
    );
    assert_eq!(found.get(&SessionId(32)).map(String::as_str), Some("one"));
    assert_eq!(
        found.get(&SessionId(33)).map(String::as_str),
        Some("two"),
        "the session the kept pane does not own"
    );
}

#[test]
fn codex_rollouts_older_than_three_days_and_headless_ones_are_not_matched() {
    let home = scratch("codex-old");
    write_rollout(
        &home,
        CODEX_ID_B,
        &codex_meta(
            CODEX_ID_B,
            "C:\\Work\\app",
            "2026-12-20T10:00:05.000Z",
            r#","originator":"codex_tui""#,
        ),
    );
    let homes = Homes {
        claude_sessions: None,
        codex: Some(home.clone()),
        agy: None,
    };
    let ten_days_later = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis(),
    )
    .expect("millis")
        + 10 * 24 * 60 * 60 * 1000;
    assert!(resolve(
        &[term(
            40,
            Kind::Codex,
            "C:\\Work\\app",
            0,
            parse("2026-12-20T10:00:00.000Z")
        )],
        &homes,
        ten_days_later
    )
    .is_empty());
    let _ = fs::remove_dir_all(&home);
}

fn parse(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text)
        .expect("time")
        .timestamp_millis()
}

#[test]
fn antigravity_conversations_match_by_workspace_and_skip_headless_runs() {
    let home = scratch("agy");
    fs::write(
        home.join("history.jsonl"),
        concat!(
            r#"{"conversationId":"conv-user","workspace":"C:\\Work\\app","display":"fix it","timestamp":1}"#, "\n",
            r#"{"conversationId":"conv-bg","workspace":"C:\\Work\\app","display":"bg","timestamp":2}"#, "\n"
        ),
    )
    .expect("write history");
    let logs = |id: &str| {
        home.join("brain")
            .join(id)
            .join(".system_generated")
            .join("logs")
    };
    fs::create_dir_all(logs("conv-user")).expect("make logs");
    fs::create_dir_all(logs("conv-bg")).expect("make logs");
    fs::write(
        logs("conv-user").join("transcript.jsonl"),
        "{\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"created_at\":\"2026-12-20T10:00:00.000Z\"}\n",
    )
    .expect("write transcript");
    fs::write(
        logs("conv-bg").join("transcript.jsonl"),
        "{\"type\":\"PLANNER_RESPONSE\",\"created_at\":\"2026-12-20T10:00:00.000Z\"}\n",
    )
    .expect("write transcript");
    let homes = Homes {
        claude_sessions: None,
        codex: None,
        agy: Some(home.clone()),
    };
    let found = resolve(
        &[term(
            50,
            Kind::Antigravity,
            "C:/Work/app",
            0,
            parse("2026-12-20T10:00:01.000Z"),
        )],
        &homes,
        parse("2026-12-20T10:05:00.000Z"),
    );
    assert_eq!(found, vec![(SessionId(50), "conv-user".to_string())]);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn resolve_with_no_agent_homes_finds_nothing() {
    let homes = Homes {
        claude_sessions: None,
        codex: None,
        agy: None,
    };
    let terms = [
        term(60, Kind::Claude, "C:\\Work\\app", 1, LAUNCH),
        term(61, Kind::Shell, "C:\\Work\\app", 0, LAUNCH),
    ];
    assert!(resolve(&terms, &homes, LAUNCH).is_empty());
}

#[test]
fn session_files_of_exited_processes_are_ignored() {
    let dir = std::env::temp_dir().join(format!("dawsha-pane-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (pid, id) in [(111u32, "alive-one"), (222u32, "gone-one")] {
        std::fs::write(
            dir.join(format!("{pid}.json")),
            format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"C:\\p","kind":"interactive"}}"#),
        )
        .unwrap();
    }
    let files = dawsha_desktop::pane_session::read_claude_files_with(&dir, |pid| pid == 111);
    let ids: Vec<_> = files.iter().map(|f| f.session_id.as_str()).collect();
    assert_eq!(ids, ["alive-one"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
