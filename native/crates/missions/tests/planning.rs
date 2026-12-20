//! Plan analysis: documents become tasks, files are matched, and edits show what must be planned again.

use dawsha_missions::limits::{DOCUMENT_BYTES, DOCUMENT_CHARS, TEXT_CHARS};
use dawsha_missions::model::{validate_plan, Autonomy, MissionTask, Plan, Worker};
use dawsha_missions::planning::{analyze, plan_impact, source_text, Analysis, Inventory, Scope};
use std::collections::BTreeMap;

fn repo() -> Inventory {
    Inventory {
        root: "/work".into(),
        head: "a".repeat(40),
        files: vec![
            "src/upload.ts".into(),
            "tests/upload.test.ts".into(),
            "README.md".into(),
        ],
    }
}

fn analyzed(source: &str, repos: &[Inventory]) -> Analysis {
    analyze(source, repos).expect("analysis should succeed")
}

#[test]
fn matches_repository_files_keeps_milestones_and_surfaces_questions() {
    let draft = analyzed("# Storage\n- [ ] Update src/upload.ts\n- [x] Done\n# Docs\n- Document README.md\nWhich format?", &[repo()]);
    assert!(draft.questions.contains(&"Which format?".to_string()));
    assert_eq!(
        draft
            .tasks
            .iter()
            .map(|t| t.milestone.as_str())
            .collect::<Vec<_>>(),
        ["Storage", "Docs"]
    );
    assert_eq!(draft.tasks[0].paths, ["src/upload.ts"]);
    assert!(draft.tasks[0]
        .tests
        .contains(&"tests/upload.test.ts".to_string()));
    assert_eq!(draft.tasks[1].needs, ["t1"]);
}

#[test]
fn leaves_ambiguous_ownership_open_and_treats_commands_as_text() {
    let goal = "Update README.md && echo hello";
    let mut other = repo();
    other.root = "/other".into();
    let draft = analyzed(goal, &[repo(), other]);
    assert_eq!(draft.tasks[0].title, goal);
    assert!(draft.tasks[0].paths.is_empty());
    assert!(!draft.questions.is_empty());
    assert!(!draft.tasks[0].tests.contains(&goal.to_string()));
}

#[test]
fn rejects_binary_oversized_and_credential_input() {
    let oversized = "x".repeat(64001);
    let euro = "€".repeat(42667);
    for source in [
        "a\0b",
        oversized.as_str(),
        euro.as_str(),
        "API_KEY=example",
        "-----BEGIN PRIVATE KEY-----",
        "Bearer example-token",
    ] {
        assert!(source_text(source).is_err(), "{source:?} should be refused");
    }
}

#[test]
fn ignores_lists_in_code_fences_and_matches_filenames_with_punctuation() {
    let draft = analyzed("Update `src/upload.ts`.\n~~~\n- echo test\n~~~", &[repo()]);
    assert_eq!(draft.tasks.len(), 1);
    assert_eq!(draft.tasks[0].paths, ["src/upload.ts"]);
}

#[test]
fn shows_the_affected_dependency_chain_and_removed_tasks_on_edit() {
    let tasks = analyzed(
        "# Build\n- Update src/upload.ts\n- Edit README.md\n# Ship\n- Test upload",
        &[repo()],
    )
    .tasks;
    let mut next = tasks.clone();
    next[0].minutes += 1;
    let bases: BTreeMap<String, String> = [("/work".to_string(), "a".to_string())].into();
    let base = Scope {
        tasks: tasks.clone(),
        bases: Some(bases.clone()),
        constraints: "A".into(),
    };
    let with = |tasks: Vec<MissionTask>| Scope {
        tasks,
        ..base.clone()
    };
    assert_eq!(plan_impact(&base, &with(next.clone())), ["t1", "t3"]);
    assert_eq!(plan_impact(&base, &with(next[1..].to_vec())), ["t1", "t3"]);
    assert!(plan_impact(&base, &base).is_empty());
    assert_eq!(
        plan_impact(
            &base,
            &Scope {
                constraints: "B".into(),
                ..base.clone()
            }
        ),
        ["t1", "t2", "t3"]
    );
    let moved: BTreeMap<String, String> = [("/work".to_string(), "b".to_string())].into();
    assert_eq!(
        plan_impact(
            &base,
            &Scope {
                bases: Some(moved),
                ..base.clone()
            }
        ),
        ["t1", "t2", "t3"]
    );
}

const PILOT: &str = "---\nstatus: draft\n---\n# Rust pilot\n\n## Goal\n\nTry a small Rust helper.\n\n## Work\n\n- Port the path check to Rust, keeping the current\n  behaviour for relative paths.\n\n  Errors stay readable.\n- Measure startup time and write the result down.\n";

#[test]
fn imports_prose_bullets_with_whole_descriptions_and_editable_criteria() {
    let draft = analyzed(PILOT, &[repo()]);
    assert_eq!(draft.title, "Rust pilot");
    assert_eq!(
        draft.tasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        [
            "Port the path check to Rust, keeping the current\nbehaviour for relative paths.\n\nErrors stay readable.",
            "Measure startup time and write the result down."
        ]
    );
    assert_eq!(
        draft
            .tasks
            .iter()
            .map(|t| t.milestone.as_str())
            .collect::<Vec<_>>(),
        ["Work", "Work"]
    );
    assert_eq!(
        draft.tasks[0].tests,
        ["Reviewer confirms: Port the path check to Rust, keeping the current behaviour for relative paths."]
    );
    assert_eq!(
        analyzed(PILOT, &[repo()]).constraints,
        "Goal: Try a small Rust helper."
    );
}

#[test]
fn reads_acceptance_criteria_files_and_scope_sections_without_turning_them_into_tasks() {
    let source = [
        "# Plan",
        "## Upload limits",
        "Reject large files.",
        "- Keep the message short",
        "### Acceptance criteria",
        "- Large files are refused",
        "- [ ] Small files pass",
        "### Files",
        "- `src/upload.ts`",
        "## Out of scope",
        "- Resumable uploads",
    ]
    .join("\n");
    let draft = analyzed(&source, &[repo()]);
    assert_eq!(draft.tasks.len(), 1);
    assert_eq!(
        draft.tasks[0].title,
        "Keep the message short\n\nReject large files."
    );
    assert_eq!(
        draft.tasks[0].tests,
        ["Large files are refused", "Small files pass"]
    );
    assert_eq!(draft.tasks[0].paths, ["src/upload.ts"]);
    assert_eq!(draft.constraints, "Out of scope: Resumable uploads");
}

#[test]
fn keeps_nested_bullets_and_inline_criteria_with_their_task() {
    let draft = analyzed(
        "- Add a limit\n  - 10 MB per file\n  Acceptance:\n  - Refuses 11 MB\n- Second",
        &[repo()],
    );
    assert_eq!(draft.tasks.len(), 2);
    assert_eq!(draft.tasks[0].title, "Add a limit\n- 10 MB per file");
    assert_eq!(draft.tasks[0].tests, ["Refuses 11 MB"]);
}

#[test]
fn turns_each_heading_with_prose_into_a_task_when_a_document_has_no_lists() {
    let draft = analyzed(
        "# Title\n## Storage\nSave drafts\nacross restarts.\n\n## Export\nWrite a CSV.",
        &[repo()],
    );
    assert_eq!(
        draft
            .tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Storage\n\nSave drafts\nacross restarts.",
            "Export\n\nWrite a CSV."
        ]
    );
}

#[test]
fn does_not_suggest_broad_file_ownership_when_a_reference_is_ambiguous() {
    let task = &analyzed("Update upload", &[repo()]).tasks[0];
    assert_eq!(task.paths, ["src/upload.ts"]);
    assert_eq!(task.tests, ["tests/upload.test.ts"]);
}

#[test]
fn reads_a_markdown_table_as_one_task_per_row_keeping_escaped_pipes() {
    let table = "# Plan\n## Steps\n| Step | Effort |\n|---|---:|\n| Build it | 2 days |\n| Ship \\| it | 1 day |\n";
    let draft = analyzed(table, &[repo()]);
    assert_eq!(
        draft
            .tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>(),
        ["Build it\nEffort: 2 days", "Ship | it\nEffort: 1 day"]
    );
}

#[test]
fn a_long_multi_phase_plan_stays_within_limits_and_becomes_a_valid_plan() {
    let plan = include_str!("../../../../tests/fixtures/missions/native-rust-port.md");
    let rust = Inventory {
        root: "/work".into(),
        head: "a".repeat(40),
        files: vec!["src/main/ptyManager.ts".into(), "tests/perf/run.ts".into()],
    };
    assert!(plan.len() > 15000);
    assert!(plan.chars().count() <= DOCUMENT_CHARS);
    assert!(plan.len() <= DOCUMENT_BYTES);
    assert_eq!(source_text(plan).expect("plan is plain text"), plan.trim());
    let too_long = "x".repeat(DOCUMENT_CHARS + 1);
    assert!(source_text(&too_long)
        .unwrap_err()
        .contains("64,000 characters"));

    let draft = analyzed(plan, &[rust]);
    let tasks: Vec<MissionTask> = draft
        .tasks
        .iter()
        .map(|t| MissionTask {
            repo: "/work".into(),
            paths: if t.paths.is_empty() {
                vec!["native/README.md".into()]
            } else {
                t.paths.clone()
            },
            ..t.clone()
        })
        .collect();
    let mission = Plan {
        bases: None,
        title: draft.title.clone(),
        constraints: draft.constraints.clone(),
        tasks: tasks.clone(),
        workers: vec![
            Worker {
                id: "a".into(),
                provider: "claude".into(),
                model: None,
            },
            Worker {
                id: "b".into(),
                provider: "claude".into(),
                model: None,
            },
        ],
        reserve: 20,
        retries: 1,
        parallel: 1,
        autonomy: Autonomy::Step,
        allow_switch: None,
    };
    assert!(validate_plan(&mission).is_ok());
    assert_eq!(draft.title, "Dawsha in native Rust");
    let by = |name: &str| {
        draft
            .tasks
            .iter()
            .filter(|t| t.milestone == name)
            .collect::<Vec<_>>()
    };
    let headings: Vec<String> = by("Delivery order and effort")
        .iter()
        .map(|t| t.title.split('\n').next().unwrap_or("").to_string())
        .collect();
    assert_eq!(
        headings,
        [
            "0. Reference build",
            "1. Risk prototypes",
            "2. Native daily driver",
            "3. Workspace",
            "4. Files and IDE",
            "5. Connected tools",
            "6. Release parity",
        ]
    );
    assert_eq!(by("Data safety and rollout").len(), 6);
    assert_eq!(by("First three pull requests").len(), 3);
    assert!(draft.tasks[1].title.contains("Engineer-weeks: 5"));
    assert!(draft.tasks[1]
        .title
        .contains("Continue only if representative memory and size gates pass"));
    assert!(draft
        .tasks
        .iter()
        .all(|t| t.title.chars().count() <= TEXT_CHARS));
    assert!(draft.tasks.iter().all(|t| !t.title.contains('…')));
}

#[test]
fn keeps_success_measures_and_background_as_constraints_without_truncating_them() {
    let plan = include_str!("../../../../tests/fixtures/missions/native-rust-port.md");
    let rust = Inventory {
        root: "/work".into(),
        head: "a".repeat(40),
        files: vec!["src/main/ptyManager.ts".into(), "tests/perf/run.ts".into()],
    };
    let constraints = analyzed(plan, &[rust]).constraints;
    assert!(constraints.chars().count() > 2000);
    assert!(constraints.chars().count() <= TEXT_CHARS);
    assert!(constraints.contains("What counts as success"));
    assert!(constraints.contains("Base Windows installer ≤40 MiB"));
    assert!(constraints.contains("Build a second desktop executable in this repository"));
}
