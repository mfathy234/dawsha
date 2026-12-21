use dawsha_debug::model::{AppStatus, ConfigKind, DebugEvent, OutputCategory, RunApp, RunMode};
use dawsha_desktop::files_ui::FilesDebugState;

#[test]
fn toggles_breakpoints_in_sorted_order_and_preserves_windows_paths() {
    let mut state = FilesDebugState::default();
    state.toggle_breakpoint(r"src\main.rs", 22);
    state.toggle_breakpoint(r"src\main.rs", 4);
    assert_eq!(state.breakpoints[0].0, r"src\main.rs");
    assert_eq!(
        state.breakpoints[0]
            .1
            .iter()
            .map(|item| item.line)
            .collect::<Vec<_>>(),
        vec![4, 22]
    );
}

#[test]
fn toggling_same_line_removes_it_and_empty_files_disappear() {
    let mut state = FilesDebugState::default();
    state.toggle_breakpoint("src/main.rs", 9);
    state.toggle_breakpoint("src/main.rs", 9);
    assert!(state.breakpoints.is_empty());
}

#[test]
fn ignores_zero_line_and_keeps_arabic_paths_intact() {
    let mut state = FilesDebugState::default();
    state.toggle_breakpoint("مصدر/برنامج.rs", 0);
    state.toggle_breakpoint("مصدر/برنامج.rs", 3);
    assert_eq!(state.breakpoints[0].0, "مصدر/برنامج.rs");
    assert_eq!(state.breakpoints[0].1[0].line, 3);
}

#[test]
fn fake_events_update_apps_and_keep_arabic_output_with_the_electron_cap() {
    let mut state = FilesDebugState::default();
    state.apply_event(DebugEvent::Apps(vec![RunApp {
        id: "app-1".into(),
        config_id: "cfg".into(),
        folder: r"C:\work".into(),
        name: "demo".into(),
        kind: ConfigKind::Node,
        mode: RunMode::Run,
        status: AppStatus::Running,
        url: None,
        started_at: 0,
        pid: Some(1),
        session_id: None,
        exit_code: None,
        restart_needed: false,
    }]));
    state.apply_event(DebugEvent::Output {
        app_id: "app-1".into(),
        text: "مرحبا".into(),
        category: OutputCategory::Stdout,
        seq: 1,
    });
    assert_eq!(state.output, "مرحبا");
    state.apply_event(DebugEvent::Output {
        app_id: "app-1".into(),
        text: "x".repeat(400_001),
        category: OutputCategory::Stdout,
        seq: 2,
    });
    assert_eq!(state.output.len(), 400_000);
    assert!(state.output.starts_with('x'));
}
