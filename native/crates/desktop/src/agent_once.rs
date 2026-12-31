//! One read-only question to an agent, run without opening a window.

use crate::pane::Kind;
use crate::side_chat::{valid_session_id, CodexMcpOff};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The agent and conversation used for one question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub kind: crate::pane::Kind,
    pub program: String,
    pub args: Vec<String>,
    pub folder: String,
    pub claude_home: Option<String>,
    pub prompt: String,
    pub limit: Duration,
}

/// The answer returned by one agent process.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub session_id: Option<String>,
    pub cost: Option<f64>,
}

/// The reason returned when the caller cancels a question.
pub const CANCELLED: &str = "The question was cancelled.";

const CLAUDE_BASE: &[&str] = &[
    "-p",
    "--output-format",
    "json",
    "--tools",
    "Read,Glob,Grep",
    "--restricted",
    "--strict-mcp-config",
];

/// Builds a read-only Claude question command, optionally forking an existing session.
pub fn claude_args(
    resume: Option<(&str, &str)>,
    model: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut args = CLAUDE_BASE
        .iter()
        .map(|arg| (*arg).to_string())
        .collect::<Vec<_>>();
    if let Some((source, new)) = resume {
        if !valid_session_id(source) || !valid_session_id(new) {
            return Err("That conversation id is not valid.".into());
        }
        args.extend([
            "--resume".into(),
            source.into(),
            "--fork-session".into(),
            "--session-id".into(),
            new.into(),
        ]);
    }
    append_model(&mut args, model)?;
    Ok(args)
}

/// Builds a read-only follow-up for a copied Claude session.
pub fn claude_again(id: &str, model: Option<&str>) -> Result<Vec<String>, String> {
    if !valid_session_id(id) {
        return Err("That conversation id is not valid.".into());
    }
    let mut args = CLAUDE_BASE
        .iter()
        .map(|arg| (*arg).to_string())
        .collect::<Vec<_>>();
    args.extend(["--resume".into(), id.into()]);
    append_model(&mut args, model)?;
    Ok(args)
}

/// Builds a read-only Codex question with MCP servers disabled.
pub fn codex_args(
    fork: Option<&str>,
    again: Option<&str>,
    model: Option<&str>,
    mcp_off: &CodexMcpOff,
) -> Result<Vec<String>, String> {
    if fork.is_some() && again.is_some() {
        return Err("Choose one Codex conversation action.".into());
    }
    let mut args = vec![
        "--disable".into(),
        "plugins".into(),
        "--disable".into(),
        "apps".into(),
    ];
    args.extend(mcp_off.args().iter().cloned());
    args.extend([
        "exec".into(),
        "--json".into(),
        "--sandbox".into(),
        "read-only".into(),
        "--skip-git-repo-check".into(),
    ]);
    append_model(&mut args, model)?;
    if let Some(id) = fork {
        if !valid_session_id(id) {
            return Err("That conversation id is not valid.".into());
        }
        args.extend(["fork".into(), id.into()]);
    } else if let Some(id) = again {
        if !valid_session_id(id) {
            return Err("That conversation id is not valid.".into());
        }
        args.extend(["resume".into(), id.into()]);
    }
    args.push("-".into());
    Ok(args)
}

fn append_model(args: &mut Vec<String>, model: Option<&str>) -> Result<(), String> {
    if let Some(model) = model.filter(|model| !model.trim().is_empty()) {
        if !dawsha_models::valid_id(model) {
            return Err("That model id is not valid.".into());
        }
        args.extend(["--model".into(), model.into()]);
    }
    Ok(())
}

pub(crate) struct ProcessOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
}

pub(crate) fn run_process(
    program: &str,
    args: &[String],
    folder: &Path,
    claude_home: Option<&str>,
    input: Option<Vec<u8>>,
    limit: Duration,
    cancel: Option<&AtomicBool>,
    stdout_limit: u64,
    stderr_limit: u64,
) -> Result<ProcessOutput, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .env_clear()
        .envs(std::env::vars_os().filter(|(key, _)| !key.to_string_lossy().starts_with("DAWSHA_")))
        .env_remove("CLAUDE_CONFIG_DIR")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(home) = claude_home {
        command.env("CLAUDE_CONFIG_DIR", Path::new(home).join(".claude"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "The agent could not start.".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Agent output was unavailable.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Agent error output was unavailable.".to_string())?;
    let out_reader = std::thread::spawn(move || read_process_output(stdout, stdout_limit));
    let err_reader = std::thread::spawn(move || read_process_output(stderr, stderr_limit));
    let input_writer = match (child.stdin.take(), input) {
        (Some(mut stdin), Some(input)) => Some(std::thread::spawn(move || {
            stdin
                .write_all(&input)
                .map_err(|_| "The question could not be sent.".to_string())
        })),
        _ => None,
    };
    let status = wait_process(&mut child, limit, cancel)?;
    if let Some(writer) = input_writer {
        writer
            .join()
            .map_err(|_| "The question could not be sent.".to_string())??;
    }
    let stdout = out_reader
        .join()
        .map_err(|_| "Agent output could not be read.".to_string())?
        .map_err(|_| "Agent output exceeded its limit or could not be read.".to_string())?;
    let stderr = err_reader
        .join()
        .map_err(|_| "Agent error output could not be read.".to_string())?
        .map_err(|_| "Agent error output exceeded its limit or could not be read.".to_string())?;
    Ok(ProcessOutput {
        stdout,
        stderr,
        status,
    })
}

fn wait_process(
    child: &mut Child,
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            end_tree(child);
            return Err(CANCELLED.into());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                end_tree(child);
                return Err("It took too long and was stopped.".into());
            }
            Err(_) => {
                end_tree(child);
                return Err("The agent stopped without an answer.".into());
            }
        }
    }
}

fn read_process_output(reader: impl Read, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "output limit exceeded",
        ));
    }
    Ok(bytes)
}

fn end_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let killer = Command::new("taskkill")
            .args(["/pid", &child.id().to_string(), "/t", "/f"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut killer) = killer {
            let started = Instant::now();
            while matches!(killer.try_wait(), Ok(None))
                && started.elapsed() < Duration::from_secs(5)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let _ = child.kill();
    let _ = child.try_wait();
}

/// Asks one question and waits for the agent to finish.
pub fn ask(question: &Question, cancel: &AtomicBool) -> Result<Answer, String> {
    let folder = Path::new(&question.folder);
    check_local_folder(
        folder,
        "The conversation folder is not a local folder that is still there.",
    )?;
    if let Some(home) = question.claude_home.as_deref() {
        check_local_folder(
            Path::new(home),
            "The account's folder is not a local folder that is still there.",
        )?;
    }
    let safe_args = match question.kind {
        Kind::Claude => {
            question.args.iter().any(|arg| arg == "--restricted")
                && question
                    .args
                    .windows(2)
                    .any(|pair| pair == ["--tools", "Read,Glob,Grep"])
        }
        Kind::Codex => question
            .args
            .windows(2)
            .any(|pair| pair == ["--sandbox", "read-only"]),
        Kind::Antigravity | Kind::Shell => false,
    };
    let unsafe_access = question.args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--permission-mode"
                | "--dangerously-skip-permissions"
                | "--allow-dangerously-skip-permissions"
                | "--full-auto"
                | "--yolo"
                | "--ask-for-approval"
                | "--dangerously-bypass-approvals-and-sandbox"
        )
    });
    if !safe_args
        || unsafe_access
        || (question.kind != Kind::Claude && question.claude_home.is_some())
    {
        return Err("The agent command is missing its read-only settings.".into());
    }
    let output = run_process(
        &question.program,
        &question.args,
        folder,
        question.claude_home.as_deref(),
        Some(question.prompt.as_bytes().to_vec()),
        question.limit,
        Some(cancel),
        4 * 1024 * 1024,
        64 * 1024,
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(agent_reason(&stderr));
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|_| "The agent stopped without an answer.".to_string())?;
    match question.kind {
        Kind::Claude => read_claude_answer(&stdout),
        Kind::Codex => read_codex_answer(&stdout),
        Kind::Antigravity | Kind::Shell => Err("This agent cannot answer a question.".into()),
    }
}

fn check_local_folder(folder: &Path, message: &str) -> Result<(), String> {
    if !dawsha_core::local_path::is_local(folder)
        || !dawsha_core::local_path::stays_local(folder)
        || !folder.is_dir()
    {
        return Err(message.into());
    }
    Ok(())
}

/// Reads Claude's JSON result, including its array form.
pub fn read_claude_answer(output: &str) -> Result<Answer, String> {
    let value: serde_json::Value = serde_json::from_str(output)
        .map_err(|_| "The agent stopped without an answer.".to_string())?;
    let result = value
        .as_array()
        .and_then(|items| items.last())
        .unwrap_or(&value);
    if result.get("type").and_then(serde_json::Value::as_str) != Some("result") {
        return Err("The agent stopped without an answer.".into());
    }
    let text = result
        .get("result")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if result.get("is_error").and_then(serde_json::Value::as_bool) == Some(true) {
        return Err(agent_reason(text));
    }
    if text.trim().is_empty() {
        return Err("The agent stopped without an answer.".into());
    }
    let session_id = result
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        .filter(|id| valid_session_id(id))
        .map(str::to_string);
    let cost = result
        .get("total_cost_usd")
        .and_then(serde_json::Value::as_f64)
        .filter(|cost| cost.is_finite() && *cost >= 0.0);
    Ok(Answer {
        text: text.to_string(),
        session_id,
        cost,
    })
}

/// Reads Codex's JSON event stream and joins completed agent messages.
pub fn read_codex_answer(output: &str) -> Result<Answer, String> {
    let mut session_id = None;
    let mut messages = Vec::new();
    for line in output.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match event.get("type").and_then(serde_json::Value::as_str) {
            Some("thread.started") => {
                session_id = event
                    .get("thread_id")
                    .and_then(serde_json::Value::as_str)
                    .filter(|id| valid_session_id(id))
                    .map(str::to_string);
            }
            Some("item.completed") => {
                let item = event.get("item");
                if item
                    .and_then(|item| item.get("type"))
                    .and_then(serde_json::Value::as_str)
                    == Some("agent_message")
                {
                    if let Some(text) = item
                        .and_then(|item| item.get("text"))
                        .and_then(serde_json::Value::as_str)
                    {
                        if !text.trim().is_empty() {
                            messages.push(text.to_string());
                        }
                    }
                }
            }
            Some("turn.failed") => {
                let message = event
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                return Err(agent_reason(message));
            }
            Some("error") => {
                let message = event
                    .get("message")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                return Err(agent_reason(message));
            }
            _ => {}
        }
    }
    if messages.is_empty() {
        return Err("The agent stopped without an answer.".into());
    }
    Ok(Answer {
        text: messages.join("\n\n"),
        session_id,
        cost: None,
    })
}

fn agent_reason(message: &str) -> String {
    let lower = message.to_ascii_lowercase();
    if lower.contains("login") || lower.contains("sign in") || lower.contains("unauthorized") {
        return "The agent is not signed in.".into();
    }
    if lower.contains("rate limit") || lower.contains("usage limit") || lower.contains("quota") {
        return "The agent's limit is reached.".into();
    }
    let one_line = message.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped = one_line.chars().take(200).collect::<String>();
    if clipped.is_empty() {
        "The agent stopped without an answer.".into()
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    #[test]
    fn reads_claude_result_object_and_array() {
        let item = serde_json::json!({
            "type": "result",
            "is_error": false,
            "result": "answer",
            "session_id": ID,
            "total_cost_usd": 0.01
        });
        let object = read_claude_answer(&item.to_string()).expect("Claude object");
        assert_eq!(object.text, "answer");
        assert_eq!(object.session_id.as_deref(), Some(ID));
        assert_eq!(object.cost, Some(0.01));
        let array = serde_json::json!([{"type":"other"}, item]);
        assert_eq!(
            read_claude_answer(&array.to_string())
                .expect("Claude array")
                .text,
            "answer"
        );
        let error = serde_json::json!({"type":"result","is_error":true,"result":"rate limit"});
        assert_eq!(
            read_claude_answer(&error.to_string()).unwrap_err(),
            "The agent's limit is reached."
        );
        let empty = serde_json::json!({"type":"result","is_error":false,"result":"  "});
        assert_eq!(
            read_claude_answer(&empty.to_string()).unwrap_err(),
            "The agent stopped without an answer."
        );
    }

    #[test]
    fn reads_codex_messages_errors_and_empty_streams() {
        let output = format!(
            "{{\"type\":\"thread.started\",\"thread_id\":\"{ID}\"}}\n{{\"type\":\"item.completed\",\"item\":{{\"type\":\"agent_message\",\"text\":\"first\"}}}}\nnoise\n{{\"type\":\"item.completed\",\"item\":{{\"type\":\"agent_message\",\"text\":\"second\"}}}}"
        );
        let answer = read_codex_answer(&output).expect("Codex messages");
        assert_eq!(answer.text, "first\n\nsecond");
        assert_eq!(answer.session_id.as_deref(), Some(ID));
        assert_eq!(
            read_codex_answer("not json").unwrap_err(),
            "The agent stopped without an answer."
        );
        let error = r#"{"type":"error","message":"login required"}"#;
        assert_eq!(
            read_codex_answer(error).unwrap_err(),
            "The agent is not signed in."
        );
        let long = format!(
            "{{\"type\":\"turn.failed\",\"error\":{{\"message\":\"{}\"}}}}",
            "x".repeat(260)
        );
        assert_eq!(read_codex_answer(&long).unwrap_err().chars().count(), 200);
    }

    #[test]
    fn claude_args_always_keep_read_only_flags() {
        let args = claude_args(
            Some((ID, "22345678-1234-1234-1234-123456789abc")),
            Some("sonnet"),
        )
        .expect("Claude args");
        for required in [
            "-p",
            "--tools",
            "Read,Glob,Grep",
            "--restricted",
            "--strict-mcp-config",
            "--fork-session",
        ] {
            assert!(args.iter().any(|arg| arg == required), "missing {required}");
        }
        assert!(claude_args(Some(("bad", ID)), None).is_err());
    }
}
