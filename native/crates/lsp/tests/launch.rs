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
fn a_server_that_cannot_start_is_reported_by_its_label() {
    let error = ProcessLauncher
        .launch(&spec("dawsha-no-such-server-binary", &["--stdio"]))
        .err()
        .expect("refused");
    assert!(error.contains("test-server"));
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
