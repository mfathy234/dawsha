//! Worker CLI arguments, the environment workers receive, and the process wrapper that returns only the final answer.

use dawsha_missions::model::Worker;
use dawsha_missions::provider::{run_cli, worker_args, worker_environment, CallError};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const PROBE: &str = "DAWSHA_MISSIONS_PROBE_WORKER";

fn worker(provider: &str, model: Option<&str>) -> Worker {
    Worker {
        id: "dev".into(),
        provider: provider.into(),
        model: model.map(str::to_string),
    }
}

fn contains_all(args: &[String], wanted: &[&str]) -> bool {
    wanted.iter().all(|w| args.iter().any(|a| a == w))
}

#[test]
fn restricts_workers_and_keeps_the_task_prompt_off_the_command_line() {
    let codex = worker_args(&worker("codex", None)).expect("codex args");
    assert!(contains_all(
        &codex,
        &[
            "--ignore-user-config",
            "--ephemeral",
            "read-only",
            "shell_tool"
        ]
    ));
    let claude = worker_args(&worker("claude", None)).expect("claude args");
    assert!(contains_all(
        &claude,
        &["--safe-mode", "--tools", "", "--strict-mcp-config"]
    ));
    assert!(worker_args(&worker("claude", Some("sonnet")))
        .expect("model")
        .contains(&"sonnet".to_string()));
    assert!(worker_args(&worker("codex", Some("--unsafe"))).is_err());
}

#[test]
fn passes_only_allow_listed_variables_and_never_api_keys() {
    let lookup = |name: &str| match name {
        "PATH" => Some("/bin".to_string()),
        "OPENAI_API_KEY" => Some("secret".to_string()),
        "ANTHROPIC_API_KEY" => Some("secret".to_string()),
        "DAWSHA_CLAUDE_HOME" => Some("/claude-home".to_string()),
        _ => None,
    };
    let env = worker_environment(&lookup, "/codex-home");
    let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
    assert!(!names.contains(&"OPENAI_API_KEY"));
    assert!(!names.contains(&"ANTHROPIC_API_KEY"));
    assert!(!names.contains(&"DAWSHA_CLAUDE_HOME"));
    assert!(env.contains(&("CODEX_HOME".to_string(), "/codex-home".to_string())));
    assert!(env.contains(&("CLAUDE_CONFIG_DIR".to_string(), "/claude-home".to_string())));
}

/// Re-runs this test binary as a fake worker. Only the probe test does anything when the marker variable is set.
#[test]
fn probe_worker() {
    if std::env::var(PROBE).ok().as_deref() != Some("1") {
        return;
    }
    use std::io::Read;
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if input.contains("quota") {
        eprintln!("usage limit reached, private log");
        std::process::exit(1);
    }
    if input.contains("oversized") {
        print!("{}", "x".repeat(300_001));
        std::process::exit(0);
    }
    eprintln!("diagnostics");
    print!("{{\"files\":[]}}");
    std::process::exit(0);
}

fn probe(prompt: &str, cancel: &AtomicBool, timeout: Duration) -> Result<String, CallError> {
    let program: PathBuf = std::env::current_exe().expect("test binary path");
    let args: Vec<String> = [
        "--exact",
        "provider::probe_worker",
        "--nocapture",
        "--test-threads=1",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let env = vec![(PROBE.to_string(), "1".to_string())];
    run_cli(
        &program,
        &args,
        &env,
        &std::env::temp_dir(),
        Some(prompt),
        cancel,
        timeout,
    )
}

#[test]
fn sends_the_prompt_on_stdin_and_returns_only_the_final_output() {
    let cancel = AtomicBool::new(false);
    let reply = probe("private goal", &cancel, Duration::from_secs(60)).expect("worker answers");
    assert!(reply.contains("{\"files\":[]}"));
    assert!(!reply.contains("diagnostics"));
}

#[test]
fn rejects_oversized_and_cancelled_replies() {
    let cancel = AtomicBool::new(false);
    assert_eq!(
        probe("oversized", &cancel, Duration::from_secs(60)),
        Err(CallError::Failed("Stopped worker.".into()))
    );
    let stopped = AtomicBool::new(true);
    assert_eq!(
        probe("private goal", &stopped, Duration::from_secs(60)),
        Err(CallError::Failed("Stopped worker.".into()))
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_stopped_worker_ends_with_what_it_started() {
    let started = std::time::Instant::now();
    let result = run_cli(
        std::path::Path::new("/bin/sh"),
        &["-c".into(), "sleep 60 & wait".into()],
        &[],
        &std::env::temp_dir(),
        None,
        &AtomicBool::new(false),
        Duration::from_millis(300),
    );
    assert_eq!(result, Err(CallError::Failed("Stopped worker.".into())));
    // The sleep holds the output open, and the call waits for its end.
    assert!(started.elapsed().as_secs() < 30);
}
