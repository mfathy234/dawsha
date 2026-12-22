//! Saved state on disk: trust approvals, breakpoints, the selected configuration, and run configuration files, all in temp folders.

mod common;

use std::fs;

use common::{folder_text, temp_folder};
use dawsha_debug::breakpoints::BreakpointStore;
use dawsha_debug::config_file::{custom_id, from_input, read_stored, write_stored, RUN_FILE};
use dawsha_debug::configs::{
    config_list, is_package_manifest, list_configs, remove_config, save_config,
};
use dawsha_debug::model::{CustomConfigInput, SourceBreakpoint};
use dawsha_debug::selected::SelectedStore;
use dawsha_debug::trust::{config_hash, TrustStore, TrustedFields};

fn input(name: &str, command: &str) -> CustomConfigInput {
    CustomConfigInput {
        id: None,
        name: name.to_string(),
        command: command.to_string(),
        args: String::new(),
        cwd: ".".to_string(),
        env: Vec::new(),
        url: None,
    }
}

fn breakpoint(line: usize) -> SourceBreakpoint {
    SourceBreakpoint {
        line,
        enabled: true,
        condition: None,
        hit_condition: None,
        log_message: None,
    }
}

#[test]
fn trust_hash_changes_when_the_command_changes() {
    let base = TrustedFields {
        command: "node server.js".into(),
        args: String::new(),
        cwd: ".".into(),
        env: vec![("B".into(), "2".into()), ("A".into(), "1".into())],
    };
    let reordered_env = TrustedFields {
        env: vec![("A".into(), "1".into()), ("B".into(), "2".into())],
        ..base.clone()
    };
    let changed = TrustedFields {
        command: "node other.js".into(),
        ..base.clone()
    };
    assert_eq!(config_hash(&base), config_hash(&reordered_env));
    assert_ne!(config_hash(&base), config_hash(&changed));
}

#[test]
fn package_manifest_match_requires_the_whole_file_name_on_windows_and_posix_paths() {
    assert!(is_package_manifest("package.json"));
    assert!(is_package_manifest(r"C:\repo\package.json"));
    assert!(is_package_manifest("apps/web/PACKAGE.JSON"));
    assert!(!is_package_manifest("package.json.backup"));
    assert!(!is_package_manifest("my-package.json"));
}

#[test]
fn trust_approval_is_saved_per_folder_and_survives_a_reload() {
    let root = temp_folder("trust-store");
    let file = root.join("trust.json");
    let folder = folder_text(&root);
    let store = TrustStore::new(file.clone());
    let hash = "a".repeat(64);
    store.set(&folder, "custom-api", &hash);
    assert_eq!(
        store.get(&folder, "custom-api").as_deref(),
        Some(hash.as_str())
    );
    assert_eq!(store.get(&folder, "other"), None);
    store.flush();
    let reloaded = TrustStore::new(file);
    assert_eq!(
        reloaded.get(&folder, "custom-api").as_deref(),
        Some(hash.as_str())
    );
}

#[test]
fn missing_trust_file_means_nothing_is_trusted() {
    let root = temp_folder("trust-missing");
    let store = TrustStore::new(root.join("absent.json"));
    assert_eq!(store.get(&folder_text(&root), "anything"), None);
}

#[test]
fn breakpoints_are_saved_per_file_and_read_back() {
    let root = temp_folder("breakpoints");
    let folder = folder_text(&root);
    let store = BreakpointStore::new(root.join("breakpoints.json"));
    store
        .set_file(
            &folder,
            "src/Program.cs",
            vec![breakpoint(12), breakpoint(30)],
        )
        .expect("set");
    store
        .set_exceptions(&folder, vec!["uncaught".into()])
        .expect("exceptions");
    store.flush();
    let saved = BreakpointStore::new(root.join("breakpoints.json"))
        .get(&folder)
        .expect("get");
    assert_eq!(saved.files.len(), 1);
    assert_eq!(saved.files[0].0, "src/Program.cs");
    assert_eq!(saved.files[0].1.len(), 2);
    assert!(saved
        .exceptions
        .iter()
        .any(|filter| filter.id == "uncaught" && filter.enabled));
}

#[test]
fn reading_breakpoints_of_an_unknown_folder_is_empty() {
    let root = temp_folder("breakpoints-empty");
    let store = BreakpointStore::new(root.join("breakpoints.json"));
    let saved = store.get(&folder_text(&root)).expect("empty read");
    assert!(saved.files.is_empty());
}

#[test]
fn selected_configuration_is_remembered_per_folder() {
    let root = temp_folder("selected");
    let file = root.join("selected.json");
    let folder = folder_text(&root);
    let store = SelectedStore::new(file.clone());
    store.set(&folder, "node-dev");
    store.flush().expect("selected store flush");
    assert_eq!(
        SelectedStore::new(file).get(&folder).as_deref(),
        Some("node-dev")
    );
}

#[test]
fn saving_a_custom_configuration_writes_run_json_and_lists_it() {
    let root = temp_folder("save-config");
    let folder = folder_text(&root);
    let id = save_config(&folder, &input("واجهة الخادم", "npm run serve")).expect("save");
    assert!(root.join(RUN_FILE).is_file());
    let (configs, _) = list_configs(&folder).expect("list");
    assert!(configs
        .iter()
        .any(|config| config.base.id == id && config.base.name == "واجهة الخادم"));
    let selected = config_list(&folder, Some(&id)).expect("config list");
    assert!(selected.configs.iter().any(|config| config.id == id));
}

#[test]
fn removing_a_custom_configuration_drops_it_from_run_json() {
    let root = temp_folder("remove-config");
    let folder = folder_text(&root);
    let id = save_config(&folder, &input("worker", "dotnet run")).expect("save");
    remove_config(&folder, &id).expect("remove");
    let (stored, _) = read_stored(&folder);
    assert!(stored.iter().all(|item| item.id != id));
}

#[test]
fn configuration_name_is_required() {
    let root = temp_folder("config-no-name");
    let result = save_config(&folder_text(&root), &input("   ", "npm start"));
    assert!(result.is_err());
}

#[test]
fn working_folder_outside_the_project_is_refused() {
    let root = temp_folder("config-bad-cwd");
    let mut bad = input("escape", "npm start");
    bad.cwd = "..".to_string();
    assert!(save_config(&folder_text(&root), &bad).is_err());
    let mut drive = input("drive", "npm start");
    drive.cwd = "C:\\Windows".to_string();
    assert!(save_config(&folder_text(&root), &drive).is_err());
}

#[test]
fn url_that_is_not_http_is_dropped_like_electron() {
    let input_value = CustomConfigInput {
        url: Some("ftp://localhost:21".into()),
        ..input("ftp", "npm start")
    };
    let stored = from_input(&input_value, "custom-ftp").expect("saved");
    assert_eq!(stored.url, None);
}

#[test]
fn custom_ids_start_with_the_name_slug_and_are_unique() {
    let first = custom_id("Web API");
    assert!(first.starts_with("custom#web-api-"));
    assert_ne!(first, custom_id("Web API"));
    assert!(custom_id("واجهة").starts_with("custom#config-"));
}

#[test]
fn damaged_run_json_is_ignored_not_fatal() {
    let root = temp_folder("config-damaged");
    let folder = folder_text(&root);
    fs::create_dir_all(root.join(".dawsha")).expect("dir");
    fs::write(root.join(RUN_FILE), "{ not json").expect("write");
    let (stored, _) = read_stored(&folder);
    assert!(stored.is_empty());
    write_stored(&folder, &[]).expect("rewrite empty");
}

#[test]
fn a_run_json_that_was_not_fully_read_is_never_rewritten() {
    let root = temp_folder("config-kept");
    let folder = folder_text(&root);
    fs::create_dir_all(root.join(".dawsha")).expect("dir");
    let good = r#"{"id":"a","name":"A","command":"npm start","args":"","cwd":"."}"#;
    let too_large = format!("{{\"configurations\":[{good}]}}{}", " ".repeat(300 * 1024));
    let too_many = format!("{{\"configurations\":[{}]}}", vec![good; 101].join(","));
    let one_bad = format!("{{\"configurations\":[{good},{{\"id\":\"b\"}}]}}");
    let cases: [&[u8]; 6] = [
        b"{ not json",
        b"[]",
        b"{\"configurations\": 5}\xff",
        too_large.as_bytes(),
        too_many.as_bytes(),
        one_bad.as_bytes(),
    ];
    for bytes in cases {
        fs::write(root.join(RUN_FILE), bytes).expect("write");
        assert!(save_config(&folder, &input("new", "npm test")).is_err());
        assert!(remove_config(&folder, "a").is_err());
        assert_eq!(fs::read(root.join(RUN_FILE)).expect("read"), bytes);
    }
}

#[test]
fn an_empty_or_valid_run_json_can_still_be_changed() {
    let root = temp_folder("config-changed");
    let folder = folder_text(&root);
    fs::create_dir_all(root.join(".dawsha")).expect("dir");
    for text in ["", "{}", "{ // a comment\n \"configurations\": [] }"] {
        fs::write(root.join(RUN_FILE), text).expect("write");
        save_config(&folder, &input("new", "npm test")).expect(text);
        assert_eq!(read_stored(&folder).0.len(), 1);
    }
}

#[test]
fn missing_folder_is_reported_as_an_error() {
    let root = temp_folder("config-missing-folder");
    let gone = root.join("does-not-exist");
    assert!(list_configs(&folder_text(&gone)).is_err());
}
