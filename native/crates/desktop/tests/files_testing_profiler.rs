use dawsha_desktop::files_ui::{FilesMode, FilesState};
use dawsha_testing::model::{TestCase, TestFramework, TestOutcome, TestResult};

#[test]
fn files_panels_start_on_explorer_with_empty_test_and_profiler_state() {
    let state = FilesState::default();
    assert_eq!(state.mode, FilesMode::Explorer);
    assert!(state.testing.tests.is_empty());
    assert!(!state.testing.running);
    assert!(state.profiler.processes.is_empty());
    assert!(state.profiler.traces.is_empty());
}

#[test]
fn test_tree_keeps_arabic_names_and_failed_test_details() {
    let mut state = FilesState::default();
    let test = TestCase::new("suite::مرحبا", TestFramework::Pytest, "مرحبا", "مجموعة");
    state.testing.add_tests(vec![test]);
    let mut result = TestResult::new("suite::مرحبا", TestOutcome::Fail, 12);
    result.message = Some("Expected true, got false".into());
    state.testing.apply_results(vec![result]);
    assert_eq!(state.testing.tests[0].name, "مرحبا");
    assert_eq!(
        state.testing.results["suite::مرحبا"].message.as_deref(),
        Some("Expected true, got false")
    );
    assert_eq!(state.testing.failed_ids(), vec!["suite::مرحبا"]);
}
