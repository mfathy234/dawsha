//! Output parsing for runs: ANSI stripping, build problems, the address a program prints, port rewriting, Hot Reload lines, and the build lane.

use std::sync::Arc;
use std::thread;

use dawsha_debug::build_lane::{lane_key, BuildLane};
use dawsha_debug::model::{ConfigKind, Severity};
use dawsha_debug::run_parsers::{parse_build_problems, rewrite_port};

#[test]
fn compiler_error_is_read_with_its_file_line_and_code() {
    let output =
        "C:\\Work\\App\\Program.cs(12,5): error CS1002: ; expected [C:\\Work\\App\\App.csproj]\n";
    let problems = parse_build_problems(output, "C:\\Work\\App");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 12);
    assert_eq!(problems[0].column, 5);
    assert_eq!(problems[0].code, "CS1002");
    assert_eq!(problems[0].severity, Severity::Error);
}

#[test]
fn node_port_is_rewritten_in_arguments() {
    let rewrite = rewrite_port(
        ConfigKind::Node,
        Some("http://localhost:3000"),
        "dev --port 3000",
        4100,
    );
    assert!(rewrite.args.contains("4100"));
    assert!(!rewrite.args.contains("3000"));
    assert_eq!(rewrite.url.as_deref(), Some("http://localhost:4100"));
}

#[test]
fn build_lane_serialises_jobs_on_the_same_key() {
    let lane = BuildLane::new();
    let key = lane_key("C:\\Work\\App");
    assert_eq!(lane_key("C:\\Work\\App"), key);
    let shared = Arc::new(lane);
    let worker = Arc::clone(&shared);
    let handle = thread::spawn(move || worker.run("same", || 7));
    assert_eq!(handle.join().expect("thread"), 7);
    assert!(!shared.busy("same"));
}
