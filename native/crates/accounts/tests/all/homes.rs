use crate::support::{creds, oauth, root, FAR_FUTURE};
use dawsha_accounts::homes::{account_of_home, home_dir, prepare, remove, signed_in};
use dawsha_accounts::LoginPaths;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const ID: &str = "0123456789abcdef";

/// A main Claude folder with a space in its path, a login, a conversation, a skill and settings that hold an API key.
fn main_folder(name: &str) -> (LoginPaths, PathBuf, PathBuf) {
    let base = root(name).join("two words");
    let main = base.join(".claude");
    for folder in ["projects/p", "skills/s"] {
        fs::create_dir_all(main.join(folder)).expect("folder");
    }
    fs::write(main.join("projects/p/talk.jsonl"), "talk").expect("talk");
    fs::write(main.join("skills/s/SKILL.md"), "skill").expect("skill");
    write(
        &main.join("settings.json"),
        &json!({
            "apiKeyHelper": "print-SECRET",
            "model": "opus",
            "env": {"ANTHROPIC_API_KEY": "SECRET", "anthropic_auth_token": "SECRET",
                    "CLAUDE_CODE_OAUTH_TOKEN": "SECRET", "KEEP": "1"}
        }),
    );
    fs::write(main.join(".credentials.json"), creds("SECRET", FAR_FUTURE)).expect("login");
    let paths = LoginPaths {
        config_json: base.join(".claude.json"),
        credentials: main.join(".credentials.json"),
    };
    write(
        &paths.config_json,
        &json!({
            "hasCompletedOnboarding": true,
            "oauthAccount": oauth("SECRET@x.com"),
            "customApiKeyResponses": {"approved": ["SECRET"]},
            "mcpServers": {"one": {}},
            "projects": {"/x": {"hasTrustDialogAccepted": true}}
        }),
    );
    let home = home_dir(&base.join("accounts"), ID).expect("home");
    (paths, main, home)
}

fn write(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).expect("write");
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json")
}

/// Every file in the folder itself, not behind its links.
fn own_files(home: &Path) -> BTreeMap<String, String> {
    fs::read_dir(home)
        .expect("home")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (name.into_owned(), fs::read_to_string(&path).expect("text"))
        })
        .collect()
}

#[test]
fn a_prepared_folder_shares_history_and_setup_but_no_login() {
    let (paths, main, home) = main_folder("homes-prepare");
    prepare(&paths, &home).expect("prepare");
    let first = own_files(&home);
    for (name, text) in &first {
        assert!(!text.contains("SECRET"), "{name} holds a login");
    }
    assert!(!home.join(".credentials.json").exists());
    assert_eq!(
        fs::read_to_string(home.join("projects/p/talk.jsonl")).expect("talk"),
        "talk"
    );
    assert!(home.join("skills/s/SKILL.md").is_file());
    fs::write(home.join("sessions/new.json"), "1").expect("write through the link");
    assert!(main.join("sessions/new.json").is_file());
    assert_eq!(
        read(&home.join("settings.json")),
        json!({"model": "opus", "env": {"KEEP": "1"}})
    );
    assert_eq!(
        read(&home.join(".claude.json")),
        json!({
            "hasCompletedOnboarding": true,
            "mcpServers": {"one": {}},
            "projects": {"/x": {"hasTrustDialogAccepted": true}}
        })
    );
    let import = &first["CLAUDE.md"];
    assert!(import.starts_with('@') && import.contains("two\\ words/.claude/CLAUDE.md"));

    prepare(&paths, &home).expect("prepare again");
    assert_eq!(own_files(&home), first);
}

#[test]
fn a_later_start_brings_in_new_servers_and_projects_and_keeps_what_claude_wrote() {
    let (paths, main, home) = main_folder("homes-refresh");
    prepare(&paths, &home).expect("prepare");
    let own = home.join(".claude.json");
    write(
        &own,
        &json!({"oauthAccount": oauth("own@x.com"), "numStartups": 3, "mcpServers": {"one": {}},
                "projects": {"/x": {"mine": true}}}),
    );
    write(
        &paths.config_json,
        &json!({"oauthAccount": oauth("main@x.com"), "numStartups": 9, "mcpServers": {"two": {}},
                "projects": {"/x": {}, "/y": {}}}),
    );
    fs::remove_file(main.join("settings.json")).expect("remove settings");
    fs::create_dir_all(main.join("agents")).expect("new shared folder");
    prepare(&paths, &home).expect("prepare again");
    assert_eq!(
        read(&own),
        json!({"oauthAccount": oauth("own@x.com"), "numStartups": 3, "mcpServers": {"two": {}},
               "projects": {"/x": {"mine": true}, "/y": {}}})
    );
    assert!(!home.join("settings.json").exists());
    assert!(home.join("agents").is_dir());
}

#[test]
fn a_folder_that_cannot_share_history_is_refused() {
    let (paths, _, home) = main_folder("homes-unlinked");
    fs::create_dir_all(home.join("projects")).expect("a real folder in the way");
    let error = prepare(&paths, &home).expect_err("refused");
    assert!(error.contains("projects"), "{error}");
}

#[test]
fn unreadable_main_files_stop_the_start_and_change_nothing() {
    let (paths, main, home) = main_folder("homes-broken");
    prepare(&paths, &home).expect("prepare");
    let before = own_files(&home);
    fs::write(&paths.config_json, "{ broken").expect("break config");
    prepare(&paths, &home).expect_err("broken config");
    fs::write(main.join("settings.json"), "[]").expect("break settings");
    prepare(&paths, &home).expect_err("broken settings");
    assert_eq!(own_files(&home), before);
}

#[test]
fn removing_the_folder_keeps_everything_behind_its_links() {
    let (paths, main, home) = main_folder("homes-remove");
    prepare(&paths, &home).expect("prepare");
    fs::write(home.join(".credentials.json"), creds("own", FAR_FUTURE)).expect("own login");
    remove(&home).expect("remove");
    assert!(!home.exists());
    assert!(main.join("projects/p/talk.jsonl").is_file());
    assert!(main.join("skills/s/SKILL.md").is_file());
    assert!(paths.credentials.is_file());
    remove(&home).expect("nothing left to remove");
}

#[test]
fn a_folder_is_signed_in_only_with_a_login_that_has_not_ended() {
    let home = root("homes-signed-in");
    let login = home.join(".credentials.json");
    write(
        &home.join(".claude.json"),
        &json!({"oauthAccount": oauth("own@x.com")}),
    );
    assert_eq!(signed_in(&home, 5), None);
    write(
        &login,
        &json!({"claudeAiOauth": {"accessToken": "a", "refreshTokenExpiresAt": 10}}),
    );
    assert_eq!(
        signed_in(&home, 5).map(|who| who.email).as_deref(),
        Some("own@x.com")
    );
    assert_eq!(signed_in(&home, 10), None);
    fs::write(&login, creds("own", FAR_FUTURE)).expect("login without an end date");
    assert!(signed_in(&home, 5).is_some());
}

#[test]
fn only_account_ids_name_a_folder() {
    let accounts = Path::new("accounts");
    for bad in ["", "..", "../../0123456789ab", "0123456789ABCDEF"] {
        assert!(home_dir(accounts, bad).is_err(), "{bad}");
    }
    let home = home_dir(accounts, ID).expect("home");
    assert_eq!(account_of_home(accounts, &home).as_deref(), Some(ID));
    assert_eq!(account_of_home(accounts, Path::new(ID)), None);
}
