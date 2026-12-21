//! The instant scan of source text, run planning and the selection rules.

use dawsha_testing::model::{TestCase, TestFramework};
use dawsha_testing::plan::{frameworks_of, plan_run, CoverageKind, PlanInput, ReportKind};
use dawsha_testing::python::python_for;
use dawsha_testing::safety::{is_safe_test_file, normalize_folder};
use dawsha_testing::scan::{csharp_namespace, scan_tests, scanned_id};
use dawsha_testing::selection::{inside_checkout, resolve_selection};
use std::collections::HashMap;
use std::path::PathBuf;

mod support;
use support::TempTree;

fn dotnet(id: &str, file: &str) -> TestCase {
    TestCase {
        file: Some(file.to_owned()),
        ..TestCase::new(id, TestFramework::Dotnet, "x", "g")
    }
}

#[test]
fn csharp_attributes_are_found_with_their_class_and_line() {
    let text = "namespace Shop.Tests;\npublic class OrdersTests\n{\n    [Fact]\n    public async Task Get_works()\n    {\n    }\n\n    [Theory]\n    [InlineData(1)]\n    public void Rounds(int v) { }\n}\n";
    let found = scan_tests(text, "tests/OrdersTests.cs");
    let pairs: Vec<(&str, &str, u32)> = found
        .iter()
        .map(|t| (t.group.as_str(), t.name.as_str(), t.line))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("OrdersTests", "Get_works", 5),
            ("OrdersTests", "Rounds", 11)
        ]
    );
    assert_eq!(
        scanned_id(&found[0], "tests/OrdersTests.cs", "Shop.Tests"),
        "Shop.Tests.OrdersTests.Get_works"
    );
    assert_eq!(csharp_namespace(text), "Shop.Tests");
}

#[test]
fn javascript_describe_it_and_test_keep_their_suite_chain() {
    let text = "describe('order lines', () => {\n  it('sums', () => {})\n  describe('empty', () => {\n    test('is zero', () => {})\n  })\n})\ntest('top', () => {})\n";
    let found = scan_tests(text, "a.test.ts");
    let pairs: Vec<(&str, &str)> = found
        .iter()
        .map(|t| (t.group.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("order lines", "sums"),
            ("order lines > empty", "is zero"),
            ("", "top")
        ]
    );
    assert_eq!(
        scanned_id(&found[1], "a.test.ts", ""),
        "a.test.ts::order lines > empty > is zero"
    );
}

#[test]
fn python_tests_are_found_in_functions_and_classes() {
    let found = scan_tests(
        "def test_a():\n    pass\nclass TestB:\n    def test_c(self):\n        pass\n",
        "tests/test_x.py",
    );
    let ids: Vec<String> = found
        .iter()
        .map(|t| scanned_id(t, "tests/test_x.py", ""))
        .collect();
    assert_eq!(
        ids,
        vec!["tests/test_x.py::test_a", "tests/test_x.py::TestB::test_c"]
    );
}

#[test]
fn unknown_files_and_huge_text_find_nothing() {
    assert!(scan_tests("[Fact]", "readme.md").is_empty());
    let huge = "[Fact]\n".repeat(400_000);
    assert!(scan_tests(&huge, "tests/Big.cs").is_empty());
}

#[test]
fn file_names_with_non_ascii_text_do_not_break_the_scan() {
    let found = scan_tests(
        "public class مرحبا\n{\n    [Fact]\n    public void Works() { }\n}\n",
        "tests/عربي.cs",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Works");
}

#[test]
fn test_file_names_and_folders_compare_without_case_on_windows() {
    assert!(is_safe_test_file("tests/a.test.ts"));
    assert!(!is_safe_test_file("../outside.ts"));
    assert!(!is_safe_test_file("-evil.ts"));
    assert!(!is_safe_test_file("C:/Windows/x.ts"));
    assert!(!is_safe_test_file("/etc/passwd"));
    assert_eq!(normalize_folder("C:\\Work\\App\\"), "c:/work/app");
    assert_eq!(normalize_folder("/work/App/"), "/work/App");
}

#[test]
fn whole_file_runs_take_no_name_filter_and_partial_ones_escape_names() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let tests = vec![TestCase {
        file: Some("pricing.test.ts".to_owned()),
        ..TestCase::new("pricing.test.ts::a (b)", TestFramework::Vitest, "a (b)", "")
    }];
    let whole = vec!["pricing.test.ts".to_owned()];
    let none: Vec<String> = Vec::new();
    let plan = |whole_files: &[String]| {
        plan_run(&PlanInput {
            folder: &folder,
            framework: TestFramework::Vitest,
            tests: &tests,
            whole_files,
            all: false,
            coverage: false,
            data_dir: &data,
            node: "node",
            python: None,
            dotnet_target: None,
        })
    };
    assert!(!plan(&whole).command.args.iter().any(|arg| arg == "-t"));
    let partial = plan(&none);
    let at = partial
        .command
        .args
        .iter()
        .position(|arg| arg == "-t")
        .expect("name filter");
    assert_eq!(partial.command.args[at + 1], "a \\(b\\)");
}

#[test]
fn dotnet_runs_build_into_their_artifacts_path_and_ask_for_trx() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let run = plan_run(&PlanInput {
        folder: &folder,
        framework: TestFramework::Dotnet,
        tests: &[],
        whole_files: &[],
        all: true,
        coverage: false,
        data_dir: &data,
        node: "node",
        python: None,
        dotnet_target: Some("x.sln"),
    });
    assert!(run.command.args.iter().any(|arg| arg == "--artifacts-path"));
    assert!(run
        .command
        .args
        .iter()
        .any(|arg| arg == "trx;LogFilePrefix=run"));
    assert_eq!(run.report.kind, ReportKind::Trx);
    assert!(run
        .command
        .args
        .join(" ")
        .replace('\\', "/")
        .contains("/data/x"));
}

#[test]
fn dotnet_filter_drops_an_unsafe_id() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let tests = vec![dotnet("A.B;rm -rf", "tests/A.cs")];
    let run = plan_run(&PlanInput {
        folder: &folder,
        framework: TestFramework::Dotnet,
        tests: &tests,
        whole_files: &[],
        all: false,
        coverage: false,
        data_dir: &data,
        node: "node",
        python: None,
        dotnet_target: None,
    });
    assert!(!run.command.args.iter().any(|arg| arg == "--filter"));
}

#[test]
fn coverage_plans_name_their_format_and_folder() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let run = plan_run(&PlanInput {
        folder: &folder,
        framework: TestFramework::Jest,
        tests: &[],
        whole_files: &[],
        all: true,
        coverage: true,
        data_dir: &data,
        node: "node",
        python: None,
        dotnet_target: None,
    });
    let coverage = run.coverage.expect("coverage planned");
    assert_eq!(coverage.kind, CoverageKind::Lcov);
    assert!(coverage.dir.ends_with("coverage"));
}

#[test]
fn pytest_puts_test_paths_after_a_separator_and_uses_the_interpreter() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let tests = vec![
        TestCase {
            file: Some("tests/test_a.py".to_owned()),
            ..TestCase::new(
                "tests/test_a.py::test_x",
                TestFramework::Pytest,
                "test_x",
                "",
            )
        },
        TestCase::new("--rootdir=/::x", TestFramework::Pytest, "x", ""),
    ];
    let run = plan_run(&PlanInput {
        folder: &folder,
        framework: TestFramework::Pytest,
        tests: &tests,
        whole_files: &[],
        all: false,
        coverage: false,
        data_dir: &data,
        node: "node",
        python: Some("python3"),
        dotnet_target: None,
    });
    assert_eq!(run.command.program, "python3");
    let at = run
        .command
        .args
        .iter()
        .position(|arg| arg == "--")
        .expect("separator");
    assert_eq!(
        &run.command.args[at..],
        &["--".to_owned(), "tests/test_a.py::test_x".to_owned()]
    );
}

#[test]
fn script_plans_drop_unsafe_files() {
    let folder = PathBuf::from("/repo");
    let data = PathBuf::from("/data/x");
    let tests = vec![
        TestCase {
            file: Some("--config=x".to_owned()),
            ..TestCase::new("a", TestFramework::Vitest, "a", "")
        },
        TestCase {
            file: Some("../b.test.ts".to_owned()),
            ..TestCase::new("b", TestFramework::Vitest, "b", "")
        },
    ];
    let run = plan_run(&PlanInput {
        folder: &folder,
        framework: TestFramework::Vitest,
        tests: &tests,
        whole_files: &[],
        all: false,
        coverage: false,
        data_dir: &data,
        node: "node",
        python: None,
        dotnet_target: None,
    });
    assert!(!run
        .command
        .args
        .iter()
        .any(|arg| arg.contains("--config=x") || arg.contains("..")));
}

#[test]
fn frameworks_of_lists_each_once_in_first_seen_order() {
    let tests = vec![
        TestCase::new("a", TestFramework::Jest, "a", ""),
        TestCase::new("b", TestFramework::Dotnet, "b", ""),
        TestCase::new("c", TestFramework::Jest, "c", ""),
    ];
    assert_eq!(
        frameworks_of(&tests),
        vec![TestFramework::Jest, TestFramework::Dotnet]
    );
}

#[test]
fn python_is_python_on_windows_and_python3_only_when_present() {
    assert_eq!(python_for(true, true), "python");
    assert_eq!(python_for(false, true), "python3");
    assert_eq!(python_for(false, false), "python");
}

#[test]
fn selection_refuses_an_undiscovered_run_and_unknown_ids() {
    let tree = TempTree::new("sel");
    let known: HashMap<String, TestCase> = HashMap::new();
    assert!(resolve_selection(tree.root(), None, &["A.B".to_owned()], &[]).is_err());
    let error = resolve_selection(tree.root(), Some(&known), &["A.C".to_owned()], &[])
        .expect_err("unknown id");
    assert!(error.contains("not one of the tests"));
}

#[test]
fn selection_refuses_option_like_ids_and_files_outside_the_checkout() {
    let tree = TempTree::new("sel-bad");
    for bad in ["-x", "--config=evil"] {
        let known = HashMap::from([(bad.to_owned(), dotnet(bad, "tests/A.cs"))]);
        assert!(resolve_selection(tree.root(), Some(&known), &[bad.to_owned()], &[]).is_err());
    }
    for file in [
        "../outside.test.ts",
        "-evil.ts",
        "/etc/passwd",
        "a/../../b.ts",
    ] {
        let known = HashMap::from([("t".to_owned(), dotnet("t", file))]);
        let error = resolve_selection(tree.root(), Some(&known), &["t".to_owned()], &[])
            .expect_err("unsafe file");
        assert!(error.contains("not inside"), "{file}: {error}");
    }
}

#[test]
fn selection_returns_the_discovered_test_and_keeps_only_known_whole_files() {
    let tree = TempTree::new("sel-ok");
    let known_test = dotnet("A.B", "tests/A.cs");
    let known = HashMap::from([("A.B".to_owned(), known_test.clone())]);
    let selection = resolve_selection(
        tree.root(),
        Some(&known),
        &["A.B".to_owned()],
        &["tests/A.cs".to_owned(), "other.ts".to_owned()],
    )
    .expect("selection");
    assert_eq!(selection.tests, vec![known_test]);
    assert_eq!(selection.whole_files, vec!["tests/A.cs".to_owned()]);
}

#[test]
fn a_symlink_inside_the_checkout_that_points_out_is_refused() {
    let tree = TempTree::new("sel-link");
    let outside = TempTree::new("sel-outside");
    outside.write("secret.cs", "class S {}");
    let link = tree.path("linked.cs");
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(outside.path("secret.cs"), &link);
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(outside.path("secret.cs"), &link);
    if made.is_ok() {
        assert!(!inside_checkout(tree.root(), "linked.cs"));
    }
    tree.write("real/ok.cs", "class O {}");
    assert!(inside_checkout(tree.root(), "real/ok.cs"));
}
