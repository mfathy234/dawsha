use dawsha_desktop::run_output::parse_ansi;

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
