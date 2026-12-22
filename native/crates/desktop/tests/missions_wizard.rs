//! Tests for what the New mission form may reach: where programs are found, who may take a task and which folders are read.

use std::path::PathBuf;

use dawsha_desktop::missions_ui::service::{find_on_path, RecentPermit};
use dawsha_desktop::missions_ui::steps::read_repository;
use dawsha_missions::engine::Permit;
use dawsha_missions::{MissionTask, Phase, Worker};
use std::sync::{Arc, Mutex};

#[test]
fn a_network_path_from_saved_data_is_refused_before_it_is_read() {
    assert_eq!(
        read_repository(r"\\server\share\repo"),
        Err("Choose a repository on this PC.".into())
    );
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
