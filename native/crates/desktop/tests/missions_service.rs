//! Tests for the Missions service: starting the engine over a temp store, reading the list, and refusing a draft that the
//! form or the repository check rejects. No worker starts and nothing touches the real data folder.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dawsha_desktop::missions_ui::quota::Readings;
use dawsha_desktop::missions_ui::service::{load, save_plan};
use dawsha_missions::quota::LimitStore;
use dawsha_missions::{Autonomy, MissionTask, Plan, Worker};

fn temp_root(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("dawsha-missions-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn readings() -> Readings {
    Arc::new(Mutex::new(LimitStore::new()))
}

fn shared(folders: &[&str]) -> Arc<Mutex<Vec<String>>> {
    Arc::new(Mutex::new(folders.iter().map(|f| f.to_string()).collect()))
}

fn plan_in(repo: &str) -> Plan {
    Plan {
        bases: None,
        title: "Add a badge".into(),
        constraints: String::new(),
        tasks: vec![MissionTask {
            id: "t1".into(),
            title: "Add the badge".into(),
            milestone: "Setup".into(),
            repo: repo.into(),
            paths: vec!["badge.rs".into()],
            needs: Vec::new(),
            tests: vec!["renders".into()],
            minutes: 15,
            quota: 5,
            verify_command: None,
        }],
        workers: ["claude-implementer", "claude-reviewer"]
            .into_iter()
            .map(|id| Worker {
                id: id.into(),
                provider: "claude".into(),
                model: Some("sonnet".into()),
            })
            .collect(),
        reserve: 20,
        retries: 1,
        parallel: 1,
        autonomy: Autonomy::Step,
        allow_switch: Some(false),
    }
}

#[test]
fn the_first_read_starts_the_engine_and_creates_the_store_in_its_folder() {
    let root = temp_root("load");
    let loaded =
        load(None, &root, shared(&[]), &readings()).expect("the engine starts over a temp folder");
    assert!(loaded.missions.is_empty());
    assert!(root.join("missions.sqlite").is_file());
    let again = load(Some(loaded.engine.clone()), &root, shared(&[]), &readings())
        .expect("reads reuse the engine");
    assert!(again.missions.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_folder_outside_the_recent_list_is_refused_before_anything_is_written() {
    let root = temp_root("form");
    let folder = root.join("project").to_string_lossy().into_owned();
    let refused = save_plan(
        None,
        &root,
        shared(&[]),
        &readings(),
        &[],
        std::slice::from_ref(&folder),
        plan_in(&folder),
        None,
    );
    assert!(refused.is_err());
    assert!(!root.join("missions.sqlite").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_folder_that_is_not_a_repository_is_refused_with_a_plain_sentence() {
    let root = temp_root("repo");
    let folder = root.join("plain");
    std::fs::create_dir_all(&folder).expect("temp folder");
    let folder_text = folder.to_string_lossy().into_owned();
    let refused = save_plan(
        None,
        &root,
        shared(&[&folder_text]),
        &readings(),
        std::slice::from_ref(&folder_text),
        std::slice::from_ref(&folder_text),
        plan_in(&folder_text),
        None,
    );
    let Err(message) = refused else {
        panic!("a plain folder is not a repository");
    };
    assert!(!message.is_empty());
    assert!(!root.join("missions.sqlite").exists());
    let _ = std::fs::remove_dir_all(&root);
}
