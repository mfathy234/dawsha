//! Reading an agent's session log for the Chat view: the part the chat shows, the handover count, the to-do list, and the
//! home folder that is missing.
use dawsha_agents::claude::project_slug;
use dawsha_chat::Turn;
use dawsha_desktop::chat::RELAY_MARK;
use dawsha_desktop::chat_log::{latest_todo, read_log};
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::fs;
use std::path::PathBuf;

const FOLDER: &str = "C:/work/app";

fn request(id: Option<&str>) -> LogRequest {
    LogRequest {
        agent: LogAgent::Claude,
        session_id: id.map(str::to_string),
        folder: FOLDER.into(),
        version: None,
    }
}

fn base(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dawsha-chat-log-{name}-{}", std::process::id()))
}

#[test]
fn no_request_or_no_log_is_an_empty_chat() {
    let read = read_log(None, None, None).unwrap_or_else(|error| panic!("{error}"));
    assert!(read.turns.is_empty());
    assert_eq!(read.handovers, 0);
    let homes = SessionHomes {
        claude_projects: base("none").join("projects"),
        codex: base("none").join("codex"),
        agy: base("none").join("agy"),
    };
    let read = read_log(
        Some(&homes),
        Some(request(Some("00000000-0000-0000-0000-000000000000"))),
        None,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(read.turns.is_empty());
}

#[test]
fn network_and_device_images_are_rejected_before_any_file_operation() {
    use std::cell::Cell;
    let canonicalize_calls = Cell::new(0);
    let read_calls = Cell::new(0);
    for path in [
        r"\\host\share\image.png",
        r"\\.\PhysicalDrive0",
        r"\??\C:\image.png",
    ] {
        let result = dawsha_desktop::chat_log::read_transcript_image_with(
            std::path::Path::new(path),
            std::path::Path::new(r"C:\project"),
            |_| {
                canonicalize_calls.set(canonicalize_calls.get() + 1);
                Err(std::io::Error::other(
                    "filesystem access is forbidden in this test",
                ))
            },
            |_| {
                read_calls.set(read_calls.get() + 1);
                Err("reader should not be called".into())
            },
        );
        assert!(result.is_err());
    }
    assert_eq!(canonicalize_calls.get(), 0);
    assert_eq!(read_calls.get(), 0);
}

#[test]
fn a_request_without_homes_says_the_home_folder_is_missing() {
    let error = read_log(None, Some(request(Some("abc"))), None).err();
    assert_eq!(error.as_deref(), Some("Could not find your home folder."));
}

#[test]
fn a_claude_log_is_read_in_the_part_the_chat_shows_with_its_to_do_list() {
    let root = base("claude");
    let _ = fs::remove_dir_all(&root);
    let projects = root.join("projects");
    let folder = projects.join(project_slug(FOLDER));
    fs::create_dir_all(&folder).unwrap_or_default();
    let lines = [
        r#"{"type":"user","message":{"role":"user","content":"first question"}}"#.to_string(),
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"first answer"}]}}"#.to_string(),
        format!(r#"{{"type":"user","message":{{"role":"user","content":"{RELAY_MARK} You are joining."}}}}"#),
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"after the handover"}]}}"#.to_string(),
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"Plan","status":"completed","activeForm":"Planning"},{"content":"Build","status":"in_progress","activeForm":"Building"}]}}]}}"#.to_string(),
    ];
    fs::write(
        folder.join("0f1e2d3c-4b5a-6978-8091-a2b3c4d5e6f7.jsonl"),
        lines.join("\n"),
    )
    .unwrap_or_default();
    let homes = SessionHomes {
        claude_projects: projects,
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let whole = read_log(
        Some(&homes),
        Some(request(Some("0f1e2d3c-4b5a-6978-8091-a2b3c4d5e6f7"))),
        None,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(whole.handovers, 1);
    assert_eq!(
        texts(&whole.turns),
        [
            "first question",
            "first answer",
            "after the handover",
            "TodoWrite"
        ]
    );
    let todo = whole.todo.unwrap_or_else(|| panic!("no to-do list"));
    assert_eq!(
        (todo.done, todo.total, todo.current.as_str()),
        (1, 2, "Building")
    );
    let part = read_log(
        Some(&homes),
        Some(request(Some("0f1e2d3c-4b5a-6978-8091-a2b3c4d5e6f7"))),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(texts(&part.turns), ["after the handover", "TodoWrite"]);
    let _ = fs::remove_dir_all(&root);
}

fn texts(turns: &[Turn]) -> Vec<&str> {
    turns.iter().map(|turn| turn.text.as_str()).collect()
}

#[test]
fn the_newest_to_do_list_wins_and_an_empty_one_is_none() {
    let older = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"Old","status":"pending"}]}}]}}"#;
    let newer = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[{"content":"Ship","status":"pending"},{"content":"Test","status":"completed"}]}}]}}"#;
    let progress =
        latest_todo(&format!("{older}\n{newer}")).unwrap_or_else(|| panic!("no to-do list"));
    assert_eq!(
        (progress.done, progress.total, progress.current.as_str()),
        (1, 2, "Ship")
    );
    let empty = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"TodoWrite","input":{"todos":[]}}]}}"#;
    assert!(latest_todo(empty).is_none());
    assert!(latest_todo("not json TodoWrite").is_none());
}
