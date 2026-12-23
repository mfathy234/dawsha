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
