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
fn a_program_that_is_not_installed_is_reported_as_missing() {
    let arguments = args(&["--version"]);
    let call = CliCall {
        cwd: "",
        program: "dawsha-no-such-program-xyz",
        args: &arguments,
        env: &[],
        stdin: None,
        timeout_ms: 5_000,
    };
    let reply = RealCli.run(&call);
    assert!(reply.missing);
    assert!(!reply.ok);
}

#[test]
fn passes_stdin_and_environment_additions() {
    let arguments = if cfg!(windows) {
        args(&["/c", "findstr", "."])
    } else {
        args(&["-c", "cat"])
    };
    let env = vec![("DAWSHA_DEVOPS_TEST".to_owned(), "fixture-value".to_owned())];
    let call = CliCall {
        cwd: "",
        program: if cfg!(windows) { "cmd" } else { "sh" },
        args: &arguments,
        env: &env,
        stdin: Some("piped-line\n"),
        timeout_ms: 20_000,
    };
    let reply = RealCli.run(&call);
    assert!(reply.ok, "message: {}", reply.message);
    assert!(reply.stdout.contains("piped-line"));

    let read_env = if cfg!(windows) {
        args(&["/c", "echo", "%DAWSHA_DEVOPS_TEST%"])
    } else {
        args(&["-c", "echo $DAWSHA_DEVOPS_TEST"])
    };
    let call = CliCall {
        cwd: "",
        program: if cfg!(windows) { "cmd" } else { "sh" },
        args: &read_env,
        env: &env,
        stdin: None,
        timeout_ms: 20_000,
    };
    assert!(RealCli.run(&call).stdout.contains("fixture-value"));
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

#[cfg(windows)]
#[test]
fn az_batch_runs_only_the_token_arguments() {
    use dawsha_devops::transport::{CliCall, CliRunner};
    let dir = std::env::temp_dir().join(format!("dawsha-az-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("az.cmd"), "@echo off\r\necho token-%1-%2\r\n").unwrap();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![dir.clone()];
    paths.extend(std::env::split_paths(&old_path));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
    let runner = dawsha_devops::real::RealCli;
    let token: Vec<String> = dawsha_devops::azure_cli::TOKEN_ARGS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let ok = runner.run(&CliCall {
        cwd: "",
        program: "az",
        args: &token,
        env: &[],
        stdin: None,
        timeout_ms: 10_000,
    });
    let other = vec!["repos".to_string(), "list".to_string()];
    let refused = runner.run(&CliCall {
        cwd: "",
        program: "az",
        args: &other,
        env: &[],
        stdin: None,
        timeout_ms: 10_000,
    });
    std::env::set_var("PATH", old_path);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(ok.ok, "{}", ok.message);
    assert_eq!(ok.stdout.trim(), "token-account-get-access-token");
    assert!(!refused.ok && !refused.missing);
}
