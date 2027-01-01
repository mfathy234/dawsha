use dawsha_lsp::launch::{Launcher, ProcessLauncher};
use dawsha_lsp::spec::ServerSpec;
use dawsha_lsp::types::Language;
use std::path::PathBuf;

fn spec(command: &str, args: &[&str]) -> ServerSpec {
    let mut spec = ServerSpec::new(
        "test:key",
        Language::Python,
        "test-server",
        command,
        args.iter().map(|arg| arg.to_string()).collect(),
        PathBuf::from("."),
    );
    spec.cwd = std::env::temp_dir();
    spec
}

#[test]
fn a_script_shim_with_shell_characters_in_its_arguments_is_refused_before_it_runs() {
    let error = ProcessLauncher
        .launch(&spec("C:/tools/server.cmd", &["--solution", "a&b.sln"]))
        .err()
        .expect("refused");
    if cfg!(windows) {
        assert!(error.contains("script shim"));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_server_ends_with_what_it_started() {
    use std::io::{BufRead, BufReader, Read};
    let script = "sleep 60 & echo started; wait";
    let server = ProcessLauncher
        .launch(&spec("/bin/sh", &["-c", script]))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut input = BufReader::new(server.input);
    let mut line = String::new();
    input.read_line(&mut line).expect("it started");
    let started = std::time::Instant::now();
    (server.kill)();
    // The sleep holds the output open for as long as it runs.
    input.read_to_string(&mut line).expect("the output ends");
    assert!(started.elapsed().as_secs() < 30);
}
