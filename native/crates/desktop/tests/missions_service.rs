//! Tests for the Missions service: starting the engine over a temp store, reading the list, and refusing a draft that the
//! form or the repository check rejects. No worker starts and nothing touches the real data folder.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dawsha_desktop::missions_ui::quota::Readings;
use dawsha_desktop::missions_ui::service::{create_draft, load};
use dawsha_desktop::missions_ui::wizard::WizardDraft;
use dawsha_missions::quota::LimitStore;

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
fn a_draft_the_form_rejects_is_refused_before_anything_is_read() {
    let root = temp_root("form");
    let folder = root.join("project");
    std::fs::create_dir_all(&folder).expect("temp folder");
    let folder_text = folder.to_string_lossy().into_owned();
    let draft = WizardDraft {
        goal: String::new(),
        folder: Some(folder_text.clone()),
        repositories: vec![folder_text.clone()],
        agent: "claude".into(),
        cap: 1,
    };
    let refused = create_draft(
        None,
        &root,
        shared(&[&folder_text]),
        &readings(),
        std::slice::from_ref(&folder_text),
        &draft,
    );
    assert!(matches!(refused, Err(ref e) if e == "Describe the goal first."));
    assert!(!root.join("missions.sqlite").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_folder_that_is_not_a_repository_is_refused_with_a_plain_sentence() {
    let root = temp_root("repo");
    let folder = root.join("plain");
    std::fs::create_dir_all(&folder).expect("temp folder");
    let folder_text = folder.to_string_lossy().into_owned();
    let draft = WizardDraft {
        goal: "Add a badge to the header".into(),
        folder: Some(folder_text.clone()),
        repositories: vec![folder_text.clone()],
        agent: "claude".into(),
        cap: 1,
    };
    let refused = create_draft(
        None,
        &root,
        shared(&[&folder_text]),
        &readings(),
        std::slice::from_ref(&folder_text),
        &draft,
    );
    let message = refused.expect_err("a plain folder is not a repository");
    assert!(!message.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
