use dawsha_desktop::run_output::{parse_ansi, FlameLayout};

#[test]
fn ansi_sgr_keeps_color_and_strips_other_escapes() {
    assert!(parse_ansi("").is_empty());
    let spans = parse_ansi("plain \u{1b}[31mred\u{1b}[0m \u{1b}[2Jdone");
    assert_eq!(
        spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<String>(),
        "plain red done"
    );
    assert_eq!(
        spans
            .iter()
            .find(|span| span.text == "red")
            .and_then(|span| span.color),
        Some([205, 49, 49])
    );
}

#[test]
fn next_port_wraps_without_overflow() {
    assert_eq!(dawsha_desktop::run_output::next_port(8080), 8081);
    assert_eq!(dawsha_desktop::run_output::next_port(u16::MAX), 1024);
}

#[test]
fn build_diagnostics_accept_project_files_and_ignore_outside_or_missing_paths() {
    use dawsha_debug::model::{BuildProblem, Severity};
    use std::fs;
    use std::path::PathBuf;
    let base = std::env::temp_dir().join(format!("dawsha-build-diagnostic-{}", std::process::id()));
    let root = base.join("project");
    let outside = base.join("outside.ts");
    let source = root.join("src").join("مرحبا.ts");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(source.parent().unwrap_or(&root)).expect("create temporary source folder");
    fs::write(&source, "const مرحبا = 1;\n").expect("write temporary source");
    fs::write(&outside, "const outside = 1;\n").expect("write outside source");
    let problem = |file: PathBuf, line| BuildProblem {
        file: file.to_string_lossy().into_owned(),
        line,
        column: 2,
        severity: Severity::Error,
        code: "TS1".into(),
        message: "Example build issue".into(),
    };
    let diagnostics = dawsha_desktop::run_output::build_diagnostics(
        root.to_string_lossy().as_ref(),
        &[
            problem(source.clone(), 2),
            problem(outside, 4),
            problem(root.join("missing.ts"), 9),
        ],
    );
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].path, "src/مرحبا.ts");
    assert_eq!(diagnostics[0].line, 2);
    let _ = fs::remove_dir_all(base);
}

#[test]
fn flame_layout_scales_children_by_total_time() {
    let data = dawsha_profiler::speedscope::FlameData {
        names: vec!["root".into(), "child".into()],
        rows: vec![(0, 0, 10.0, 2.0, -1), (1, 0, 4.0, 4.0, 0)],
        total_ms: 10.0,
        threads: 1,
        samples: 10,
        hot: Vec::new(),
        truncated: false,
    };
    let boxes = FlameLayout::new(&data).layout(100.0);
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[1].width, 40.0);
}

#[test]
fn empty_flame_has_no_boxes() {
    let data = dawsha_profiler::speedscope::FlameData {
        names: Vec::new(),
        rows: Vec::new(),
        total_ms: 0.0,
        threads: 0,
        samples: 0,
        hot: Vec::new(),
        truncated: false,
    };
    assert!(FlameLayout::new(&data).layout(100.0).is_empty());
}
