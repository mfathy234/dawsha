//! Report readers: TRX, vitest and jest JSON, pytest collect and JUnit, the dotnet test list, failure details and coverage.

use dawsha_testing::coverage::{coverage_for, covered_percent, parse_cobertura, parse_lcov};
use dawsha_testing::model::{TestOutcome, TestResult};
use dawsha_testing::parse_common::{expected_actual, stack_location, to_project_relative};
use dawsha_testing::parse_dotnet::parse_dotnet_list;
use dawsha_testing::parse_js::{parse_jest_json, parse_vitest_list};
use dawsha_testing::parse_python::{match_pytest_id, parse_junit, parse_pytest_collect};
use dawsha_testing::parse_trx::parse_trx;
use std::fs;
use std::path::Path;

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/testing")
        .join(name);
    fs::read_to_string(path).expect("fixture")
}

fn by<'a>(results: &'a [TestResult], id: &str) -> Option<&'a TestResult> {
    results.iter().find(|result| result.id == id)
}

#[test]
fn trx_reads_pass_fail_and_skip_with_durations() {
    let results = parse_trx(&fixture("dotnet.trx"), "/repo");
    assert_eq!(
        by(
            &results,
            "Shop.Api.Tests.OrdersControllerTests.Get_returns_order"
        )
        .map(|r| (r.outcome, r.ms)),
        Some((TestOutcome::Pass, 12))
    );
    assert_eq!(
        by(
            &results,
            "Shop.Api.Tests.PricingTests.Discount_applies_over_100"
        )
        .map(|r| r.outcome),
        Some(TestOutcome::Skip)
    );
}

#[test]
fn trx_reads_expected_actual_and_the_failing_line() {
    let results = parse_trx(&fixture("dotnet.trx"), "/repo");
    let failed = by(
        &results,
        "Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals",
    )
    .expect("result");
    assert_eq!(failed.outcome, TestOutcome::Fail);
    assert_eq!(failed.expected.as_deref(), Some("124.00"));
    assert_eq!(failed.actual.as_deref(), Some("81.50"));
    assert_eq!(
        failed.file.as_deref(),
        Some("tests/Shop.Api.Tests/OrdersControllerTests.cs")
    );
    assert_eq!(failed.line, Some(14));
}

#[test]
fn trx_folds_theory_cases_into_one_worst_result_and_decodes_entities() {
    let results = parse_trx(&fixture("dotnet.trx"), "/repo");
    let rounds: Vec<&TestResult> = results
        .iter()
        .filter(|r| r.id == "Shop.Api.Tests.PricingTests.Rounds")
        .collect();
    assert_eq!(rounds.len(), 1);
    assert_eq!(rounds[0].outcome, TestOutcome::Fail);
    assert_eq!(rounds[0].message.as_deref(), Some("boom & bust"));
    assert_eq!(rounds[0].ms, 3);
}

#[test]
fn trx_with_no_results_is_empty_and_bad_input_is_harmless() {
    assert!(parse_trx("", "/repo").is_empty());
    assert!(parse_trx("<TestRun><Results></Results></TestRun>", "/repo").is_empty());
}

#[test]
fn jest_json_report_gives_ids_outcomes_and_expected_actual() {
    let results = parse_jest_json(&fixture("vitest-results.json"), "/repo");
    let pairs: Vec<(&str, TestOutcome)> =
        results.iter().map(|r| (r.id.as_str(), r.outcome)).collect();
    assert_eq!(
        pairs,
        vec![
            (
                "pricing.test.ts::formats currency with two decimals",
                TestOutcome::Pass
            ),
            (
                "pricing.test.ts::order lines > sums order lines",
                TestOutcome::Fail
            ),
            (
                "pricing.test.ts::order lines > handles an empty order",
                TestOutcome::Skip
            ),
        ]
    );
    let failed = &results[1];
    assert_eq!(failed.expected.as_deref(), Some("124"));
    assert_eq!(failed.actual.as_deref(), Some("81.5"));
    assert_eq!(failed.file.as_deref(), Some("pricing.test.ts"));
    assert_eq!(failed.line, Some(12));
}

#[test]
fn vitest_list_gives_tests_with_their_suite_chain() {
    let tests = parse_vitest_list(&fixture("vitest-list.json"), "/repo");
    assert_eq!(tests.len(), 3);
    let second = &tests[1];
    assert_eq!(second.id, "pricing.test.ts::order lines > sums order lines");
    assert_eq!(second.group, "order lines");
    assert_eq!(second.name, "sums order lines");
    assert_eq!(second.file.as_deref(), Some("pricing.test.ts"));
}

#[test]
fn json_readers_survive_bad_json() {
    assert!(parse_jest_json("not json", "/repo").is_empty());
    assert!(parse_vitest_list("{\"a\":1}", "/repo").is_empty());
}

#[test]
fn pytest_collect_gives_node_ids_without_parameters() {
    let tests = parse_pytest_collect(&fixture("pytest-collect.txt"));
    let ids: Vec<&str> = tests.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "tests/test_pricing.py::test_discount",
            "tests/test_pricing.py::TestRounding::test_half_up"
        ]
    );
    assert_eq!(tests[1].group, "TestRounding");
    assert_eq!(tests[1].name, "test_half_up");
}

#[test]
fn junit_cases_map_back_to_node_ids() {
    let known: Vec<String> = parse_pytest_collect(&fixture("pytest-collect.txt"))
        .into_iter()
        .map(|t| t.id)
        .collect();
    let results = parse_junit(&fixture("pytest.xml"), &known, "/repo");
    let pairs: Vec<(&str, TestOutcome)> =
        results.iter().map(|r| (r.id.as_str(), r.outcome)).collect();
    assert_eq!(
        pairs,
        vec![
            ("tests/test_pricing.py::test_discount", TestOutcome::Pass),
            (
                "tests/test_pricing.py::TestRounding::test_half_up",
                TestOutcome::Fail
            ),
        ]
    );
    assert_eq!(results[1].expected.as_deref(), Some("124"));
    assert_eq!(results[1].actual.as_deref(), Some("81.5"));
}

#[test]
fn junit_rebuilds_an_id_when_the_test_is_not_known() {
    assert_eq!(
        match_pytest_id(&[], "pkg.test_a.TestB", "test_c"),
        "pkg/test_a.py::TestB::test_c"
    );
}

#[test]
fn dotnet_list_reads_names_after_the_header_and_ignores_noise() {
    let tests = parse_dotnet_list(&fixture("dotnet-list.txt"));
    assert_eq!(tests.len(), 4);
    assert_eq!(tests[0].group, "OrdersControllerTests");
    assert_eq!(tests[0].name, "Get_returns_order");
    assert!(parse_dotnet_list("nothing here").is_empty());
}

#[test]
fn expected_actual_handles_the_assertion_styles() {
    let pair = |expected: &str, actual: &str| (Some(expected.to_owned()), Some(actual.to_owned()));
    let found = expected_actual("Expected: 1\nBut was:  2");
    assert_eq!((found.expected, found.actual), pair("1", "2"));
    let found = expected_actual("Expected: 1\nReceived: 2");
    assert_eq!((found.expected, found.actual), pair("1", "2"));
    let found = expected_actual("E   assert 81.5 == 124");
    assert_eq!((found.expected, found.actual), pair("124", "81.5"));
    let found = expected_actual("expected 81.5 to be 124");
    assert_eq!((found.expected, found.actual), pair("124", "81.5"));
    let found = expected_actual("plain");
    assert_eq!((found.expected, found.actual), (None, None));
}

#[test]
fn expected_actual_strips_terminal_colours() {
    let found = expected_actual("\u{1b}[31mExpected: 1\u{1b}[0m\nActual: 2");
    assert_eq!(
        (found.expected.as_deref(), found.actual.as_deref()),
        (Some("1"), Some("2"))
    );
}

#[test]
fn stack_location_finds_the_first_project_frame_and_relativises_it() {
    assert_eq!(
        stack_location("at System.Foo()\n at X() in /repo/a/B.cs:line 9"),
        Some(("/repo/a/B.cs".to_owned(), 9))
    );
    assert_eq!(
        stack_location("at node_modules/x/y.js:1:1\n at f (/repo/src/a.ts:3:4)"),
        Some(("/repo/src/a.ts".to_owned(), 3))
    );
    assert_eq!(
        to_project_relative("/repo/src/a.ts", "/repo").as_deref(),
        Some("src/a.ts")
    );
    assert_eq!(to_project_relative("/other/a.ts", "/repo"), None);
    assert_eq!(
        to_project_relative("src\\a.ts", "/repo").as_deref(),
        Some("src/a.ts")
    );
}

#[test]
fn project_relative_paths_compare_drive_letters_without_case() {
    assert_eq!(
        to_project_relative("C:\\Repo\\Src\\a.ts", "c:\\repo").as_deref(),
        Some("Src/a.ts")
    );
    assert_eq!(to_project_relative("C:/Repo/a.ts", "D:/Repo"), None);
}

#[test]
fn cobertura_reads_lines_with_partial_branches() {
    let map = parse_cobertura(&fixture("dotnet.cobertura.xml"));
    let lines = coverage_for(&map, "src/Shop.Api/OrdersController.cs", "/repo");
    let pairs: Vec<(u32, u64, bool)> = lines
        .iter()
        .map(|row| (row.line, row.hits, row.partial))
        .collect();
    assert_eq!(pairs, vec![(10, 3, false), (11, 1, true), (12, 0, false)]);
    assert_eq!(covered_percent(&lines), 67);
}

#[test]
fn lcov_marks_a_line_partial_when_a_branch_was_not_taken() {
    let map = parse_lcov(&fixture("lcov.info"));
    let pairs = |file: &str| -> Vec<(u32, u64, bool)> {
        coverage_for(&map, file, "/repo")
            .iter()
            .map(|row| (row.line, row.hits, row.partial))
            .collect()
    };
    assert_eq!(
        pairs("src/pricing.ts"),
        vec![(1, 2, false), (2, 0, false), (3, 4, true)]
    );
    assert_eq!(pairs("src/other.ts"), vec![(7, 1, false)]);
    assert!(pairs("src/none.ts").is_empty());
}

#[test]
fn coverage_percent_of_no_lines_is_zero() {
    assert_eq!(covered_percent(&[]), 0);
}
