//! The real command runner: runs a program without a shell, passes stdin and environment, reports missing programs, and kills at the timeout.

use dawsha_devops::real::RealCli;
use dawsha_devops::transport::{CliCall, CliRunner};

fn echo_call(args: &[String], timeout_ms: u64) -> CliCall<'_> {
    let (program, _) = if cfg!(windows) {
        ("cmd", ())
    } else {
        ("sh", ())
    };
    CliCall {
        cwd: "",
        program,
        args,
        env: &[],
        stdin: None,
        timeout_ms,
    }
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

#[test]
fn runs_a_program_and_returns_its_output() {
    let arguments = if cfg!(windows) {
        args(&["/c", "echo", "hi"])
    } else {
        args(&["-c", "echo hi"])
    };
    let reply = RealCli.run(&echo_call(&arguments, 20_000));
    assert!(reply.ok, "message: {}", reply.message);
    assert!(reply.stdout.contains("hi"));
    assert!(!reply.missing);
}

#[test]
fn a_program_running_past_its_timeout_is_stopped() {
    let arguments = if cfg!(windows) {
        args(&["/c", "ping", "-n", "30", "127.0.0.1"])
    } else {
        args(&["-c", "sleep 30"])
    };
    let started = std::time::Instant::now();
    let reply = RealCli.run(&echo_call(&arguments, 300));
    assert!(!reply.ok);
    assert!(!reply.missing);
    assert_eq!(reply.message, "The command timed out.");
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}
