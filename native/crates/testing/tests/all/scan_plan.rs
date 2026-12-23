//! The instant scan of source text, run planning and the selection rules.

use dawsha_testing::model::{TestCase, TestFramework};
use dawsha_testing::plan::{plan_run, PlanInput};
use dawsha_testing::scan::{csharp_namespace, scan_tests, scanned_id};
use dawsha_testing::selection::{inside_checkout, resolve_selection};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::support::TempTree;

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
