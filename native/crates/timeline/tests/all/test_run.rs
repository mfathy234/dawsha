//! Ports tests/unit/testRun.test.ts: test command detection and runner output counts.

use dawsha_timeline::test_run::{is_test_command, parse_test_counts, TestCounts};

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
