use dawsha_chat::{images, todo, transcript, Turn};
use std::fs;
use std::path::PathBuf;

fn temp_dir(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("dawsha-chat-{label}-{}", crate::support::unique()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temp folder should be created");
    path
}

#[test]
fn reads_claude_and_codex_turns_and_removes_harness_text() {
    let claude = r#"{"type":"user","uuid":"u","message":{"content":"مرحبا"}}
{"type":"user","message":{"content":"<system-reminder>hidden</system-reminder>"}}
{"type":"assistant","message":{"content":[{"type":"text","text":"أهلاً"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"passed"}]}}"#;
    assert_eq!(
        transcript::parse("claude", claude),
        vec![
            Turn {
                role: "user".into(),
                text: "مرحبا".into(),
                id: "u".into(),
                image_data: Vec::new(),
                image_paths: Vec::new(),
                image_errors: Vec::new(),
                ..Turn::default()
            },
            Turn {
                role: "assistant".into(),
                text: "أهلاً".into(),
                image_data: Vec::new(),
                image_paths: Vec::new(),
                image_errors: Vec::new(),
                ..Turn::default()
            },
            Turn {
                role: "tool".into(),
                text: "cargo test".into(),
                tool: Some(Box::new(dawsha_chat::ToolCall {
                    id: "t1".into(),
                    verb: "Ran".into(),
                    target: "cargo test".into(),
                    output: "passed".into(),
                    done: true,
                    ..dawsha_chat::ToolCall::default()
                })),
                image_data: Vec::new(),
                image_paths: Vec::new(),
                image_errors: Vec::new(),
                ..Turn::default()
            },
        ]
    );
    let codex = r#"{"type":"event_msg","payload":{"type":"user_message","message":"Hi"}}
{"type":"event_msg","payload":{"type":"agent_message","message":"Hello"}}
{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"cargo test","aggregated_output":"ok"}}}"#;
    assert_eq!(transcript::parse("codex", codex).len(), 3);
}

#[test]
fn reads_todo_state_and_releases_only_folder_images() {
    let dir = temp_dir("images");
    let img_dir = dir.join("C_\\work");
    fs::create_dir_all(&img_dir).unwrap();
    let saved = images::save(&img_dir, "shot.png", b"image").unwrap();
    assert_eq!(fs::read(&saved).unwrap(), b"image");
    images::release(&img_dir, &saved).unwrap();
    assert!(!saved.exists());
    let todo_file = dir.join("todo.json");
    fs::write(&todo_file, r#"{"steps":[{"text":"اختبار","status":"completed"},{"text":"Build","status":"in_progress","active":"Building"}]}"#).unwrap();
    let state = todo::read(&todo_file).unwrap();
    assert_eq!(state.done, 1);
    assert_eq!(state.total, 2);
    assert_eq!(state.current, "Building");
}
