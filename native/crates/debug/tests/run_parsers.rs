//! Output parsing for runs: ANSI stripping, build problems, the address a program prints, port rewriting, Hot Reload lines, and the build lane.

mod common;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dawsha_debug::build_lane::{lane_key, BuildLane};
use dawsha_debug::model::{ConfigKind, Severity};
use dawsha_debug::run_parsers::{
    parse_build_problems, port_of, rewrite_port, strip_ansi, tail_line, url_from_output,
    WatchTracker,
};

#[test]
fn ansi_colour_codes_are_removed() {
    assert_eq!(strip_ansi("\u{1b}[31merror\u{1b}[0m: بناء"), "error: بناء");
}

#[test]
fn empty_output_has_no_problems_and_no_url() {
    assert!(parse_build_problems("", "C:\\Work\\App").is_empty());
    assert_eq!(url_from_output(""), None);
    assert_eq!(tail_line(""), "");
}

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
fn warnings_are_kept_apart_from_errors() {
    let output = "C:\\Work\\App\\Program.cs(3,1): warning CS0168: The variable 'x' is declared but never used\n";
    let problems = parse_build_problems(output, "C:\\Work\\App");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].severity, Severity::Warning);
}

#[test]
fn arabic_file_names_in_build_output_are_kept() {
    let output = "C:\\Work\\App\\ملف.cs(7,2): error CS1513: } expected\n";
    let problems = parse_build_problems(output, "C:\\Work\\App");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].file.ends_with("ملف.cs"));
}

#[test]
fn first_local_address_is_taken_from_program_output() {
    assert_eq!(
        url_from_output("Now listening on: http://0.0.0.0:5000.\n").as_deref(),
        Some("http://localhost:5000")
    );
    assert_eq!(
        url_from_output("ready at http://localhost:3000/app").as_deref(),
        Some("http://localhost:3000/app")
    );
    assert_eq!(url_from_output("open https://example.com/docs"), None);
}

#[test]
fn port_comes_from_explicit_port_or_scheme_default() {
    assert_eq!(port_of(Some("http://localhost:5173")), Some(5173));
    assert_eq!(port_of(Some("https://localhost")), Some(443));
    assert_eq!(port_of(Some("http://localhost")), Some(80));
    assert_eq!(port_of(None), None);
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
fn watch_line_produces_a_hot_reload_event_for_the_app() {
    let mut tracker = WatchTracker::new("app-1");
    assert!(tracker.feed("dotnet watch Building...", 1_000).is_some());
    assert!(tracker
        .feed("dotnet watch File changed: Views/Home.razor", 1_100)
        .is_none());
    let applied = tracker
        .feed("dotnet watch Hot reload of changes succeeded.", 1_400)
        .expect("applied event");
    assert_eq!(applied.app_id, "app-1");
    assert_eq!(applied.ms, Some(300));
    assert_eq!(applied.file.as_deref(), Some("Views/Home.razor"));
}

#[test]
fn tail_line_joins_the_last_three_lines() {
    assert_eq!(tail_line("first\nsecond\n\n"), "first second");
    assert_eq!(tail_line("a\nb\nc\nd"), "b c d");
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

#[test]
fn held_lane_reports_busy_until_released() {
    let lane = BuildLane::new();
    let guard = lane.acquire("project");
    assert!(lane.busy("project"));
    drop(guard);
    assert!(!lane.busy("project"));
    thread::sleep(Duration::from_millis(1));
}
