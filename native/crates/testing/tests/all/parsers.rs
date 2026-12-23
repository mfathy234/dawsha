//! Report readers: TRX, vitest and jest JSON, pytest collect and JUnit, the dotnet test list, failure details and coverage.

use dawsha_testing::coverage::{coverage_for, covered_percent, parse_cobertura};
use dawsha_testing::model::{TestOutcome, TestResult};
use dawsha_testing::parse_common::to_project_relative;
use dawsha_testing::parse_dotnet::parse_dotnet_list;
use dawsha_testing::parse_js::parse_jest_json;
use dawsha_testing::parse_python::{parse_junit, parse_pytest_collect};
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
fn dotnet_list_reads_names_after_the_header_and_ignores_noise() {
    let tests = parse_dotnet_list(&fixture("dotnet-list.txt"));
    assert_eq!(tests.len(), 4);
    assert_eq!(tests[0].group, "OrdersControllerTests");
    assert_eq!(tests[0].name, "Get_returns_order");
    assert!(parse_dotnet_list("nothing here").is_empty());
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
