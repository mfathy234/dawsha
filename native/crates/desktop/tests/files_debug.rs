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
