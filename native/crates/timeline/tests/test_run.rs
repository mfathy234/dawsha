//! Ports tests/unit/testRun.test.ts: test command detection and runner output counts.

use dawsha_timeline::test_run::{is_test_command, parse_test_counts, test_summary, TestCounts};

#[test]
fn detects_test_commands() {
    for command in [
        "npm test",
        "npm run test:unit",
        "pnpm test -- --watch=false",
        "yarn test",
        "npx vitest run",
        "vitest",
        "npx jest --ci",
        "pytest -q tests/",
        "python -m pytest",
        "go test ./...",
        "cargo test --all",
        "dotnet test Foo.sln",
        "cd app && npm test",
        "npx playwright test tests/e2e/x.spec.ts",
    ] {
        assert!(
            is_test_command(command),
            "{command} should be a test command"
        );
    }
}

#[test]
fn ignores_other_commands() {
    for command in [
        "npm install",
        "git status",
        "echo pytest-cov",
        "cat test.txt",
        "npm run build",
        "go build ./...",
    ] {
        assert!(
            !is_test_command(command),
            "{command} should not be a test command"
        );
    }
}

fn counts(passed: Option<u64>, failed: Option<u64>) -> Option<TestCounts> {
    Some(TestCounts { passed, failed })
}

#[test]
fn reads_a_vitest_summary() {
    assert_eq!(
        parse_test_counts(
            " Test Files  1 failed | 3 passed (4)\n      Tests  1 failed | 23 passed (24)\n"
        ),
        counts(Some(23), Some(1))
    );
}

#[test]
fn reads_a_jest_summary() {
    assert_eq!(
        parse_test_counts("Test Suites: 2 passed, 2 total\nTests:       24 passed, 24 total\n"),
        counts(Some(24), None)
    );
}

#[test]
fn reads_a_pytest_summary_with_colour_codes() {
    let esc = char::from(27);
    assert_eq!(
        parse_test_counts(&format!(
            "{esc}[31m=== 2 failed, 10 passed in 1.2s ==={esc}[0m"
        )),
        counts(Some(10), Some(2))
    );
}

#[test]
fn sums_cargo_test_results_across_crates() {
    let out = "test result: ok. 5 passed; 0 failed; 0 ignored\ntest result: FAILED. 3 passed; 1 failed; 0 ignored\n";
    assert_eq!(parse_test_counts(out), counts(Some(8), Some(1)));
}

#[test]
fn reads_a_dotnet_summary() {
    assert_eq!(
        parse_test_counts("Failed!  - Failed:     1, Passed:    23, Skipped:     0, Total:    24"),
        counts(Some(23), Some(1))
    );
}

#[test]
fn counts_go_test_packages_and_failures() {
    assert_eq!(
        parse_test_counts("ok  \tpkg/a\t0.2s\nok  \tpkg/b\t0.1s\nFAIL\tpkg/c\t0.3s\n"),
        counts(Some(2), Some(1))
    );
    assert_eq!(
        parse_test_counts("--- PASS: TestA (0.00s)\n--- FAIL: TestB (0.00s)\nFAIL\n"),
        counts(Some(1), Some(1))
    );
}

#[test]
fn returns_none_when_there_is_no_summary() {
    assert_eq!(
        parse_test_counts("compiling...\nerror: cannot find module"),
        None
    );
}

#[test]
fn words_the_counts_hiding_a_zero_failure_count() {
    assert_eq!(
        test_summary(
            &TestCounts {
                passed: Some(23),
                failed: Some(1)
            },
            Some(false)
        ),
        "23 passed · 1 failed"
    );
    assert_eq!(
        test_summary(
            &TestCounts {
                passed: Some(24),
                failed: Some(0)
            },
            Some(true)
        ),
        "24 passed"
    );
    assert_eq!(test_summary(&TestCounts::default(), Some(true)), "passed");
    assert_eq!(test_summary(&TestCounts::default(), Some(false)), "failed");
    assert_eq!(test_summary(&TestCounts::default(), None), "ran");
}
