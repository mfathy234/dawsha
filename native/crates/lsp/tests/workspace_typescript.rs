mod common;

use common::{temp_dir, write};
use dawsha_lsp::servers::tsserver_of;
use dawsha_lsp::workspace_typescript::{digest_of, WorkspaceTypescript};
use std::fs;
use std::time::{Duration, SystemTime};

fn project_with_tsserver(name: &str) -> std::path::PathBuf {
    let folder = temp_dir(name);
    write(
        &folder,
        "node_modules/typescript/lib/tsserver.js",
        "server code",
    );
    write(
        &folder,
        "node_modules/typescript/lib/typescript.js",
        "compiler",
    );
    write(&folder, "node_modules/typescript/package.json", "{}");
    folder
}

fn age(path: &std::path::Path) {
    let old = SystemTime::now() - Duration::from_secs(60);
    let file = fs::OpenOptions::new().write(true).open(path).expect("open");
    file.set_modified(old).expect("set mtime");
}

#[test]
fn an_approved_tsserver_stays_approved_until_its_files_change() {
    let folder = project_with_tsserver("ts-approval");
    let store = WorkspaceTypescript::new(folder.join("app-data").join("approvals.json"));
    let own = tsserver_of(&folder);
    age(&own);
    assert_eq!(store.approve(&folder).expect("approve"), Some(own.clone()));
    assert!(store.approved(&folder, &own));
    fs::write(&own, "changed server code").expect("rewrite");
    age(&own);
    assert!(!store.approved(&folder, &own));
}

#[test]
fn a_different_tsserver_path_is_never_approved() {
    let folder = project_with_tsserver("ts-other-path");
    let store = WorkspaceTypescript::new(folder.join("approvals.json"));
    let own = tsserver_of(&folder);
    age(&own);
    store.approve(&folder).expect("approve");
    assert!(!store.approved(&folder, &folder.join("elsewhere").join("tsserver.js")));
}

#[test]
fn approval_without_a_project_tsserver_does_nothing() {
    let folder = temp_dir("ts-no-own");
    let store = WorkspaceTypescript::new(folder.join("approvals.json"));
    assert_eq!(store.candidate(&folder), None);
    assert_eq!(store.approve(&folder).expect("approve"), None);
    assert!(!store.approved(&folder, &tsserver_of(&folder)));
}

#[test]
fn revoke_forgets_the_approval() {
    let folder = project_with_tsserver("ts-revoke");
    let store = WorkspaceTypescript::new(folder.join("approvals.json"));
    let own = tsserver_of(&folder);
    age(&own);
    store.approve(&folder).expect("approve");
    store.revoke(&folder).expect("revoke");
    assert!(!store.approved(&folder, &own));
}

#[test]
fn a_damaged_approvals_file_approves_nothing() {
    let folder = project_with_tsserver("ts-damaged");
    let file = folder.join("approvals.json");
    write(&folder, "approvals.json", "{ not json");
    let store = WorkspaceTypescript::new(&file);
    let own = tsserver_of(&folder);
    assert!(!store.approved(&folder, &own));
}

#[test]
fn the_digest_covers_the_files_the_server_loads() {
    let folder = project_with_tsserver("ts-digest");
    let own = tsserver_of(&folder);
    let before = digest_of(&own).expect("digest");
    write(&folder, "node_modules/typescript/lib/tsc.js", "more");
    let after = digest_of(&own).expect("digest");
    assert_ne!(before, after);
}

#[test]
fn approval_stops_when_the_server_cannot_be_hashed_and_does_not_write() {
    let folder = temp_dir("ts-unreadable");
    let own = tsserver_of(&folder);
    fs::create_dir_all(&own).expect("a directory occupies the server path");
    let approvals = folder.join("outside-data").join("approvals.json");
    let store = WorkspaceTypescript::new(&approvals);

    let error = store
        .approve(&folder)
        .expect_err("unreadable server is refused");

    assert!(error.to_string().contains("Could not verify"));
    assert!(!approvals.exists());
}
