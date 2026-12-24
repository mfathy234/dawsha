//! Tests that change the process environment, so they get a program of their own.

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
