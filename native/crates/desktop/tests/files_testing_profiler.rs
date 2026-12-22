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

#[test]
fn failure_details_and_coverage_summary_keep_source_and_line_counts() {
    let mut state = FilesState::default();
    let mut result = TestResult::new("arabic", TestOutcome::Fail, 12);
    result.message = Some("assertion failed".into());
    result.expected = Some("expected".into());
    result.actual = Some("actual".into());
    result.stack = Some("at tests/hello.rs:9".into());
    result.file = Some("tests/hello.rs".into());
    result.line = Some(9);
    state.testing.apply_results(vec![result]);
    state.testing.set_coverage_lines(&[
        dawsha_testing::model::TestCoverageLine {
            line: 1,
            hits: 1,
            partial: false,
        },
        dawsha_testing::model::TestCoverageLine {
            line: 2,
            hits: 0,
            partial: false,
        },
        dawsha_testing::model::TestCoverageLine {
            line: 3,
            hits: 1,
            partial: true,
        },
    ]);
    assert_eq!(
        state.testing.results["arabic"].file.as_deref(),
        Some("tests/hello.rs")
    );
    assert_eq!(state.testing.results["arabic"].line, Some(9));
    assert_eq!(state.testing.covered_percent, Some(67));
    assert_eq!(
        (state.testing.covered_lines, state.testing.total_lines),
        (2, 3)
    );
}

#[test]
fn profiler_fake_results_update_counter_trace_and_heap_state() {
    use dawsha_profiler::counters::CounterSample;
    use dawsha_profiler::model::{CounterRead, OpenTrace, TraceInfo};
    use dawsha_profiler::speedscope::{FlameData, HotSpot};
    let mut state = FilesState::default();
    assert!(state.profiler.apply_counter_read(CounterRead {
        running: true,
        samples: vec![CounterSample {
            seq: 3,
            cpu: Some(21.0),
            ..CounterSample::default()
        }],
        error: None,
    }));
    assert_eq!(state.profiler.counter_seq, 3);
    let trace = TraceInfo {
        id: "trace-1".into(),
        label: "trace.json".into(),
        at: 0,
        bytes: 10,
        duration_ms: Some(20.0),
        samples: Some(2),
    };
    state.profiler.apply_trace(OpenTrace {
        trace,
        flame: FlameData {
            names: Vec::new(),
            rows: Vec::new(),
            total_ms: 20.0,
            threads: 1,
            samples: 2,
            hot: vec![HotSpot {
                name: "مرحبا".into(),
                kind: 0,
                self_ms: 5.0,
                total_ms: 10.0,
            }],
            truncated: false,
        },
    });
    assert_eq!(state.profiler.opened_trace.as_deref(), Some("trace-1"));
    assert!(state.profiler.hot_paths[0].contains("مرحبا"));
    assert_eq!(state.profiler.traces.len(), 1);
}

#[test]
fn discarding_a_recording_waits_for_the_answer_and_no_keeps_it() {
    use dawsha_desktop::app::{self, App, Msg};
    use dawsha_desktop::files_ui::{FilesMsg, ProfilerConfirm};

    let mut app = App::new(None, String::new(), Default::default());
    app.settings_file = None;

    let _ = app::update(&mut app, Msg::Files(FilesMsg::ProfilerRecordCancel));
    assert_eq!(app.files.profiler.confirm, Some(ProfilerConfirm::Discard));

    let _ = app::update(&mut app, Msg::Files(FilesMsg::ProfilerConfirm(false)));
    assert_eq!(app.files.profiler.confirm, None);
}
