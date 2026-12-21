use dawsha_http::{
    atomic_json, delete_folder_preview, delete_request_preview, load_machine_state,
    load_workspace_with_secrets, prune_responses, read_response, save_machine_state, save_response,
    save_workspace_with_secrets, SecretProvider,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

struct MemorySecrets(RefCell<BTreeMap<(String, String), String>>);

impl SecretProvider for MemorySecrets {
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .borrow()
            .get(&(scope.to_owned(), key.to_owned()))
            .cloned())
    }

    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String> {
        self.0
            .borrow_mut()
            .insert((scope.to_owned(), key.to_owned()), value.to_owned());
        Ok(())
    }
}

struct XorCipher;

impl dawsha_http::MachineCipher for XorCipher {
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.iter().map(|byte| byte ^ 42).collect())
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        self.encrypt(ciphertext)
    }
}

fn temp_root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dawsha-http-{label}-{}", std::process::id()))
}

fn workspace() -> Value {
    json!({
        "projectDir": null,
        "activeEnvironmentId": null,
        "globals": [
            {"key":"password","type":"secret","sharedValue":"shared-secret","currentValue":"current-secret","enabled":true},
            {"key":"host","type":"default","sharedValue":"shared-host","currentValue":"private-host","enabled":true}
        ],
        "environments": [],
        "collections": [{
            "id":"c","name":"Demo","dir":"","auth":{"type":"bearer","token":"header-secret"},
            "scripts":{"preRequest":"","postResponse":""},"variables":[],"folders":{},"order":["r"],
            "requests":{"r":{"id":"r","name":"Get","kind":"http","method":"GET",
                "params":[],"pathVariables":[],"headers":[{"key":"X-Api-Key","value":"header-private","enabled":true}],"url":"http://localhost?apiKey=query-private","body":{"type":"none"},"auth":{"type":"none"},
                "scripts":{"preRequest":"","postResponse":""},"settings":{},"examples":[]}}
        }]
    })
}

#[test]
fn shared_workspace_files_exclude_secret_and_current_values_and_reload_through_provider() {
    let root = temp_root("secret-port");
    let _ = fs::remove_dir_all(&root);
    let secrets = MemorySecrets(RefCell::new(BTreeMap::new()));
    let machine_root = root.with_extension("machine-data");
    let machine_file = machine_root.join("current.json");
    save_workspace_with_secrets(&root, &workspace(), &machine_file, &XorCipher, &secrets)
        .expect("workspace saved");
    let files = all_text(&root);
    for value in [
        "shared-secret",
        "current-secret",
        "private-host",
        "header-secret",
        "header-private",
        "query-private",
    ] {
        assert!(!files.contains(value));
    }
    let loaded = load_workspace_with_secrets(&root, &machine_file, &XorCipher, &secrets)
        .expect("workspace loaded");
    assert_eq!(loaded["globals"][0]["currentValue"], "current-secret");
    assert_eq!(loaded["globals"][1]["currentValue"], "private-host");
    assert!(loaded["collections"][0]["auth"]["token"]
        .as_str()
        .is_some_and(|token| token.starts_with("{{")));
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(machine_root);
}

#[test]
fn machine_state_is_encrypted_and_missing_state_is_empty_object() {
    let root = temp_root("machine-port");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temp folder");
    let file = root.join("current.json");
    assert_eq!(
        load_machine_state(&file, &XorCipher).expect("empty state"),
        json!({
            "values":{}, "activeEnvironmentId":null, "cookies":[], "history":[], "tabs":[],
            "activeTab":null, "responses":{}, "trusted":[], "untrusted":[], "mocks":[], "runs":[]
        })
    );
    save_machine_state(&file, &json!({"cookie":"machine-private"}), &XorCipher)
        .expect("state saved");
    assert!(!fs::read_to_string(&file)
        .expect("read file")
        .contains("machine-private"));
    assert_eq!(
        load_machine_state(&file, &XorCipher).expect("state loaded"),
        json!({
            "values":{}, "activeEnvironmentId":null, "cookies":[], "history":[], "tabs":[],
            "activeTab":null, "responses":{}, "trusted":[], "untrusted":[], "mocks":[], "runs":[],
            "cookie":"machine-private"
        })
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn machine_history_and_run_records_use_electron_caps() {
    let root = temp_root("machine-caps");
    let _ = fs::remove_dir_all(&root);
    let file = root.join("current.json");
    let history = (0..=dawsha_http::MACHINE_HISTORY_LIMIT)
        .map(|n| json!(n))
        .collect::<Vec<_>>();
    let runs = (0..=dawsha_http::MACHINE_RUN_LIMIT)
        .map(|n| json!(n))
        .collect::<Vec<_>>();
    save_machine_state(&file, &json!({"history":history,"runs":runs}), &XorCipher)
        .expect("capped state saved");
    let state = load_machine_state(&file, &XorCipher).expect("state loaded");
    assert_eq!(
        state["history"].as_array().map(Vec::len),
        Some(dawsha_http::MACHINE_HISTORY_LIMIT)
    );
    assert_eq!(
        state["runs"].as_array().map(Vec::len),
        Some(dawsha_http::MACHINE_RUN_LIMIT)
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn workspace_rename_removes_old_managed_json_and_boundary_rejects_escape() {
    let root = temp_root("managed-cleanup");
    let _ = fs::remove_dir_all(&root);
    let value = workspace();
    dawsha_http::save_workspace(&root, &value).expect("workspace saved");
    let old = root
        .join(dawsha_http::slug("Demo", "c"))
        .join("collection.json");
    assert!(old.is_file());
    let old_request = root
        .join(dawsha_http::slug("Demo", "c"))
        .join(format!("{}.json", dawsha_http::slug("Get", "r")));
    let mut renamed = value;
    renamed["collections"][0]["requests"]["r"]["name"] = json!("Updated request");
    dawsha_http::save_workspace(&root, &renamed).expect("request renamed");
    assert!(!old_request.exists());
    assert!(root
        .join(dawsha_http::slug("Demo", "c"))
        .join(format!(
            "{}.json",
            dawsha_http::slug("Updated request", "r")
        ))
        .is_file());
    renamed["collections"][0]["name"] = json!("Renamed");
    dawsha_http::save_workspace(&root, &renamed).expect("workspace renamed");
    assert!(!old.exists());
    assert!(root
        .join(dawsha_http::slug("Renamed", "c"))
        .join("collection.json")
        .is_file());
    let outside = root.parent().unwrap_or(&root).join("outside.json");
    assert!(dawsha_http::validate_boundary(&outside, &root).is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn first_workspace_save_creates_missing_dawsha_boundary_folder() {
    let project = temp_root("new-project");
    let root = project.join(".dawsha").join("http");
    let _ = fs::remove_dir_all(&project);
    dawsha_http::save_workspace(&root, &workspace()).expect("first workspace save");
    assert!(root.join("globals.json").is_file());
    let _ = fs::remove_dir_all(project);
}

#[test]
fn workspace_transactions_preserve_both_concurrent_changes() {
    let root = temp_root("workspace-transactions");
    let _ = fs::remove_dir_all(&root);
    dawsha_http::save_workspace(&root, &workspace()).expect("initial workspace");
    let first_root = root.clone();
    let first = std::thread::spawn(move || {
        dawsha_http::transaction_workspace(&first_root, |workspace| {
            workspace["globals"]
                .as_array_mut()
                .ok_or_else(|| "invalid globals".to_owned())?
                .push(json!({"key":"first","type":"default","sharedValue":"1","enabled":true}));
            Ok(())
        })
    });
    let second_root = root.clone();
    let second = std::thread::spawn(move || {
        dawsha_http::transaction_workspace(&second_root, |workspace| {
            workspace["globals"]
                .as_array_mut()
                .ok_or_else(|| "invalid globals".to_owned())?
                .push(json!({"key":"second","type":"default","sharedValue":"2","enabled":true}));
            Ok(())
        })
    });
    first
        .join()
        .expect("first transaction thread")
        .expect("first transaction");
    second
        .join()
        .expect("second transaction thread")
        .expect("second transaction");
    let loaded = dawsha_http::load_workspace(&root).expect("workspace loaded");
    assert!(loaded["globals"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|row| row["key"] == "first")));
    assert!(loaded["globals"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|row| row["key"] == "second")));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn workspace_boundary_rejects_linked_directories() {
    let root = temp_root("linked-boundary");
    let outside = root.with_extension("external");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&root).expect("workspace folder");
    fs::create_dir_all(&outside).expect("external folder");
    let link = root.join("linked");
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&outside, &link);
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(&outside, &link);
    if linked.is_ok() {
        assert!(dawsha_http::validate_boundary(&link.join("escape.json"), &root).is_err());
        assert!(dawsha_http::atomic_json_with_boundary(
            &link.join("escape.json"),
            &json!({"outside":true}),
            Some(&root)
        )
        .is_err());
        assert!(!outside.join("escape.json").exists());
    }
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(outside);
}

#[test]
fn workspace_loader_rejects_a_linked_globals_file() {
    let root = temp_root("linked-globals");
    let outside = root.with_extension("outside-file");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_file(&outside);
    fs::create_dir_all(&root).expect("workspace folder");
    fs::write(&outside, "[]").expect("external JSON");
    let linked = root.join("globals.json");
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(&outside, &linked);
    #[cfg(windows)]
    let result = std::os::windows::fs::symlink_file(&outside, &linked);
    if result.is_ok() {
        assert!(dawsha_http::load_workspace(&root).is_err());
    }
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_file(outside);
}

#[test]
fn responses_are_encrypted_split_at_inline_limit_and_pruned_by_age() {
    let root = temp_root("response-port");
    let _ = fs::remove_dir_all(&root);
    let body = "a".repeat(dawsha_http::INLINE_BODY_LIMIT + 5);
    save_response(&root, "large", &json!({"bodyText":body}), &XorCipher).expect("response saved");
    let envelope = fs::read_to_string(root.join("large.json")).expect("envelope read");
    assert!(!envelope.contains("aaaaaa"));
    assert!(root.join("large.body").is_file());
    assert_eq!(
        read_response(&root, "large", &XorCipher)
            .expect("response read")
            .unwrap()["bodyText"],
        body
    );
    save_response(&root, "old", &json!({"bodyText":"old"}), &XorCipher)
        .expect("old response saved");
    std::thread::sleep(std::time::Duration::from_millis(20));
    save_response(&root, "new", &json!({"bodyText":"new"}), &XorCipher)
        .expect("new response saved");
    prune_responses(&root, &["new".to_owned()], 10_000).expect("prune complete");
    assert!(!root.join("old.json").exists());
    assert!(root.join("new.json").exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn delete_previews_return_all_nested_ids_without_mutating_workspace() {
    let mut value = workspace();
    value["collections"][0]["folders"] = json!({"f":{"id":"f","name":"Folder","order":["g","r"]},"g":{"id":"g","name":"Child","order":["r2"]}});
    value["collections"][0]["requests"]["r2"] = json!({"id":"r2","name":"Second"});
    assert_eq!(
        delete_folder_preview(&value, "c", "f").expect("preview"),
        vec!["f", "g", "r2", "r"]
    );
    assert_eq!(
        delete_request_preview(&value, "c", "r").expect("preview"),
        vec!["r"]
    );
    assert!(value["collections"][0]["folders"].get("f").is_some());
}

#[test]
fn failed_atomic_replacement_keeps_previous_file() {
    let root = temp_root("atomic-port");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temp folder");
    let path = root.join("current.json");
    fs::create_dir(&path).expect("destination directory");
    fs::write(path.join("before.txt"), "before").expect("existing destination contents");
    assert!(atomic_json(&path, &json!({"after":true})).is_err());
    assert_eq!(
        fs::read_to_string(path.join("before.txt")).expect("old file kept"),
        "before"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn missing_response_is_empty_and_arabic_names_make_safe_windows_paths() {
    let root = temp_root("arabic-path");
    let _ = fs::remove_dir_all(&root);
    assert!(read_response(&root, "missing", &XorCipher)
        .expect("missing response")
        .is_none());
    let file = root.join(format!(
        "{}\\.dawsha\\http",
        dawsha_http::slug("مساحة العمل", "workspace")
    ));
    atomic_json(&file.join("globals.json"), &json!([])).expect("Arabic path saved");
    assert!(file.join("globals.json").is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn credentials_in_auth_raw_json_and_examples_are_removed_from_shared_files() {
    let root = temp_root("clean-all-credentials");
    let _ = fs::remove_dir_all(&root);
    let mut value = workspace();
    value["collections"][0]["requests"]["r"]["auth"] = json!({
        "type":"bearer", "token":"auth-token-private"
    });
    value["collections"][0]["requests"]["r"]["url"] =
        json!("http://user:url-password-private@localhost/?apiKey=query-private");
    value["globals"].as_array_mut().expect("globals").push(json!({
        "key":"apiToken", "type":"default", "sharedValue":"inferred-secret-private", "currentValue":"inferred-secret-private", "enabled":true
    }));
    value["collections"][0]["requests"]["r"]["body"] = json!({
        "type":"raw", "language":"json", "text":"{\"api_token\":\"body-token-private\",\"label\":\"Ø§Ù„Ø³Ø±\"}"
    });
    value["collections"][0]["requests"]["r"]["examples"] = json!([{
        "id":"example", "name":"Saved", "headers":[
            {"key":"Authorization","value":"Bearer example-token-private","enabled":true},
            {"key":"Authorization","value":"Basic example-basic-private","enabled":true}
        ],
        "body":"{\"clientSecret\":\"example-body-private\"}"
    }]);
    let secrets = MemorySecrets(RefCell::new(BTreeMap::new()));
    let machine_root = root.with_extension("machine-data");
    let machine_file = machine_root.join("current.json");
    save_workspace_with_secrets(&root, &value, &machine_file, &XorCipher, &secrets)
        .expect("workspace saved");
    let text = all_text(&root);
    for literal in [
        "auth-token-private",
        "url-password-private",
        "inferred-secret-private",
        "body-token-private",
        "example-token-private",
        "example-basic-private",
        "example-body-private",
    ] {
        assert!(!text.contains(literal), "shared workspace leaked {literal}");
    }
    assert!(secrets
        .0
        .borrow()
        .contains_key(&("globals".to_owned(), "apiToken".to_owned())));
    for expected_key in ["globals:request_r_token", "globals:request_r_api_token"] {
        assert!(
            text.contains(expected_key),
            "missing secret reference {expected_key}"
        );
    }
    assert!(secrets.0.borrow().len() >= 4);
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(machine_root);
}

fn all_text(root: &Path) -> String {
    let mut result = String::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                result.push_str(&all_text(&path));
            } else if let Ok(text) = fs::read_to_string(path) {
                result.push_str(&text);
            }
        }
    }
    result
}
