//! Tests for the New mission form's rules: what it checks, the workers an agent brings and the plan a draft becomes.

use std::path::PathBuf;

use dawsha_desktop::missions_ui::service::{find_on_path, RecentPermit};
use dawsha_desktop::missions_ui::wizard::{agent_workers, plan_for, validate, WizardDraft};
use dawsha_missions::engine::Permit;
use dawsha_missions::planning::Analysis;
use dawsha_missions::{Autonomy, MissionTask, Phase, Worker};
use std::sync::{Arc, Mutex};

fn draft(goal: &str, folder: Option<&str>, agent: &str, cap: i64) -> WizardDraft {
    WizardDraft {
        goal: goal.into(),
        folder: folder.map(str::to_string),
        repositories: folder.into_iter().map(str::to_string).collect(),
        agent: agent.into(),
        cap,
    }
}

fn recent() -> Vec<String> {
    vec!["C:/work/app".to_string(), "C:/work/lib".to_string()]
}

#[test]
fn a_complete_draft_passes_the_form_checks() {
    let ok = draft("Add a badge", Some("C:/work/app"), "claude", 2);
    assert_eq!(validate(&ok, &recent()), Ok(()));
}

#[test]
fn the_form_names_the_first_thing_missing() {
    let empty = draft("   ", Some("C:/work/app"), "claude", 1);
    assert_eq!(
        validate(&empty, &recent()),
        Err("Describe the goal first.".into())
    );
    let no_folder = draft("Add a badge", None, "claude", 1);
    assert_eq!(
        validate(&no_folder, &recent()),
        Err("Choose a repository from the recent folders.".into())
    );
    let unknown_folder = draft("Add a badge", Some("C:/elsewhere"), "claude", 1);
    assert_eq!(
        validate(&unknown_folder, &recent()),
        Err("Choose a repository from the recent folders.".into())
    );
    let unknown_agent = draft("Add a badge", Some("C:/work/app"), "gemini", 1);
    assert_eq!(
        validate(&unknown_agent, &recent()),
        Err("Choose Claude, Codex or Antigravity.".into())
    );
}

#[test]
fn the_worker_cap_is_between_one_and_the_agents_two_workers() {
    let none = draft("Add a badge", Some("C:/work/app"), "codex", 0);
    assert_eq!(
        validate(&none, &recent()),
        Err("Choose between 1 and 2 concurrent jobs.".into())
    );
    let too_many = draft("Add a badge", Some("C:/work/app"), "codex", 3);
    assert_eq!(
        validate(&too_many, &recent()),
        Err("Choose between 1 and 2 concurrent jobs.".into())
    );
}

#[test]
fn the_default_draft_is_claude_with_one_job_and_no_folder() {
    let d = WizardDraft::default();
    assert_eq!(d.agent, "claude");
    assert_eq!(d.cap, 1);
    assert_eq!(d.folder, None);
    assert!(d.goal.is_empty());
}

#[test]
fn an_agent_brings_its_implementer_then_its_reviewer_with_the_preset_models() {
    let claude = agent_workers("claude").expect("claude");
    let ids: Vec<&str> = claude.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, vec!["claude-implementer", "claude-reviewer"]);
    assert!(claude.iter().all(|w| w.provider == "claude"));
    assert_eq!(claude[0].model.as_deref(), Some("sonnet"));

    let codex = agent_workers("codex").expect("codex");
    assert_eq!(codex[1].id, "codex-reviewer");
    assert_eq!(codex[0].model.as_deref(), Some(""));

    assert!(agent_workers("agy").is_ok());
    assert!(agent_workers("unknown").is_err());
}

#[test]
fn a_draft_becomes_a_step_plan_with_the_defaults_and_the_base_commit() {
    let analysis = Analysis {
        tasks: vec![MissionTask {
            id: "t1".into(),
            title: "Add the badge".into(),
            milestone: "1. Setup".into(),
            repo: "C:/work/app".into(),
            paths: vec!["src/badge.rs".into()],
            needs: Vec::new(),
            tests: vec!["renders".into()],
            minutes: 30,
            quota: 5,
            verify_command: None,
        }],
        questions: Vec::new(),
        constraints: "Keep the header.".into(),
        title: "Add the badge".into(),
    };
    let workers = agent_workers("claude").expect("workers");
    let plan = plan_for(analysis, "C:/work/app", "abc123", workers, 2);
    assert_eq!(plan.title, "Add the badge");
    assert_eq!(plan.tasks.len(), 1);
    assert_eq!(
        plan.constraints,
        "Change only the listed files. Preserve existing behavior outside the goal.\nKeep the header."
    );
    assert_eq!(plan.reserve, 20);
    assert_eq!(plan.retries, 1);
    assert_eq!(plan.parallel, 2);
    assert_eq!(plan.autonomy, Autonomy::Step);
    assert_eq!(plan.allow_switch, Some(false));
    let bases = plan.bases.expect("bases");
    assert_eq!(bases.get("C:/work/app").map(String::as_str), Some("abc123"));
    assert_eq!(plan.workers.len(), 2);
}

#[test]
fn a_program_is_found_on_path_with_the_windows_extension() {
    let dir = std::env::temp_dir().join(format!("dawsha-missions-ui-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    std::fs::write(dir.join("claude.exe"), b"").expect("fake program");
    let path = std::env::join_paths([dir.clone()]).expect("path");
    assert_eq!(
        find_on_path("claude", &path, true),
        Some(dir.join("claude.exe"))
    );
    assert_eq!(find_on_path("codex", &path, true), None);
    assert_eq!(find_on_path("claude", &path, false), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_worker_may_only_take_a_task_in_a_recent_folder_with_its_preset_model() {
    let folder =
        std::env::temp_dir().join(format!("dawsha-missions-ui-permit-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    let repo = folder.to_string_lossy().into_owned();
    let permit = RecentPermit {
        folders: Arc::new(Mutex::new(vec![repo.clone()])),
    };
    let task = MissionTask {
        id: "t1".into(),
        title: "Add".into(),
        milestone: "1".into(),
        repo: repo.clone(),
        paths: vec!["a.txt".into()],
        needs: Vec::new(),
        tests: vec!["ok".into()],
        minutes: 30,
        quota: 5,
        verify_command: None,
    };
    let implementer = Worker {
        id: "claude-implementer".into(),
        provider: "claude".into(),
        model: Some("sonnet".into()),
    };
    let reviewer = Worker {
        id: "claude-reviewer".into(),
        provider: "claude".into(),
        model: Some("sonnet".into()),
    };
    assert!(permit.permit(&implementer, &task, Phase::Work).is_some());
    assert!(permit.permit(&reviewer, &task, Phase::Work).is_none());
    assert!(permit.permit(&reviewer, &task, Phase::Review).is_some());
    let wrong_model = Worker {
        model: Some("opus".into()),
        ..implementer.clone()
    };
    assert!(permit.permit(&wrong_model, &task, Phase::Work).is_none());
    let other = MissionTask {
        repo: PathBuf::from("C:/somewhere/else")
            .to_string_lossy()
            .into_owned(),
        ..task
    };
    assert!(permit.permit(&implementer, &other, Phase::Work).is_none());
    let _ = std::fs::remove_dir_all(&folder);
}
