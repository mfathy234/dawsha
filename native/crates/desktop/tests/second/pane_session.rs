//! Which agent session each agent pane runs: Claude Code by its session files, Codex and Antigravity by folder and start.
//! Every test works in its own folder under the temp folder, never in the real home.

use dawsha_core::ids::SessionId;
use dawsha_desktop::pane::Kind;
use dawsha_desktop::pane_session::{
    match_claude, match_rollouts, read_agy_rollouts, read_codex_rollouts, resolve, with_holders,
    with_owners, ClaudeFile, Homes, Rollout, RolloutCache, Term,
};
use dawsha_winsafe::process_tree::ProcessEntry;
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

/// Two panes started together through a starter program, and a Claude outside Dawsha in the same folder.
#[test]
fn panes_started_together_keep_their_own_chats() {
    let folder = "C:\\Work\\app";
    let process = |pid, parent_pid, created| ProcessEntry {
        pid,
        parent_pid,
        created: Some(created),
        image: "x.exe".into(),
    };
    let processes = [
        process(5, 1, 1),
        process(10, 5, 10),
        process(20, 5, 10),
        process(11, 10, 12),
        process(21, 20, 11),
        process(31, 5, 11),
    ];
    let files = vec![
        claude_file(21, "second", folder, LAUNCH + 100),
        claude_file(31, "outside", folder, LAUNCH + 101),
        claude_file(11, "first", folder, LAUNCH + 900),
    ];
    let terms = [
        term(1, Kind::Claude, folder, 10, LAUNCH),
        term(2, Kind::Claude, folder, 20, LAUNCH),
        term(3, Kind::Claude, folder, 30, LAUNCH),
    ];
    let found = match_claude(&terms, &with_owners(&terms, files, &processes));
    assert_eq!(found.get(&SessionId(1)).map(String::as_str), Some("first"));
    assert_eq!(found.get(&SessionId(2)).map(String::as_str), Some("second"));
    assert_eq!(found.get(&SessionId(3)), None, "nothing is guessed");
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

/// The process that holds a Codex log open says whose chat it is, even for panes that share a folder.
#[test]
fn codex_panes_take_the_log_their_own_process_holds() {
    let folder = "C:\\Work\\app";
    let rollout = |id: &str, after: i64| Rollout {
        id: id.into(),
        cwd: folder.into(),
        started_at: LAUNCH + after,
        headless: false,
    };
    let process = |pid, parent_pid| ProcessEntry {
        pid,
        parent_pid,
        created: Some(u64::from(pid)),
        image: "x.exe".into(),
    };
    let processes = [
        process(5, 1),
        process(10, 5),
        process(20, 5),
        process(11, 10),
        process(31, 5),
    ];
    // The second pane had been given the first one's chat.
    let mut wrong = term(2, Kind::Codex, folder, 20, LAUNCH);
    wrong.session = Some("first".into());
    let terms = vec![term(1, Kind::Codex, folder, 10, LAUNCH), wrong];
    let holders = [
        ("first".to_string(), vec![11]),
        ("outside".to_string(), vec![31]),
    ]
    .into();
    let rollouts = vec![rollout("first", 100), rollout("outside", 200)];
    let (terms, rollouts) = with_holders(terms, rollouts, &holders, &processes);
    let found = match_rollouts(&terms, &rollouts);
    assert_eq!(found.get(&SessionId(1)).map(String::as_str), Some("first"));
    assert_eq!(found.get(&SessionId(2)), None, "nothing is guessed");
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

/// Looking at one agent's logs must not forget the other's, or every log is opened again on every scan.
#[test]
fn a_log_is_opened_once_and_an_unfinished_one_until_its_first_line_is_there() {
    let codex = scratch("once-codex");
    let agy = scratch("once-agy");
    fs::write(agy.join("history.jsonl"), "").expect("write history");
    let day = codex.join("sessions").join("2026").join("12").join("20");
    fs::create_dir_all(&day).expect("make day");
    let log = day.join(format!("rollout-2026-12-20T10-00-00-{CODEX_ID_A}.jsonl"));
    fs::write(&log, "{\"type\":\"session_meta\",\"payl").expect("write half a line");
    let now = chrono::Utc::now().timestamp_millis();
    let mut cache = RolloutCache::new();
    assert!(read_codex_rollouts(&codex, now, &mut cache).is_empty());
    let line = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{CODEX_ID_A}\",\"cwd\":\"C:/w\",\"timestamp\":\"2026-12-20T10:00:00.000Z\"}}}}\n"
    );
    fs::write(&log, line).expect("finish the line");
    assert_eq!(read_codex_rollouts(&codex, now, &mut cache).len(), 1);
    assert!(read_agy_rollouts(&agy, now, &mut cache).is_empty());
    assert!(cache.get(&log).is_some_and(Result::is_ok), "still known");
    let _ = fs::remove_dir_all(&codex);
    let _ = fs::remove_dir_all(&agy);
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
