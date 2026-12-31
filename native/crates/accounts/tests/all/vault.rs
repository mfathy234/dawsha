use crate::support::{id_for, root, FakeCipher};
use dawsha_accounts::login::{read_credentials, write_credentials};
use dawsha_accounts::vault::validate_id;
use dawsha_accounts::{
    login_paths, read_oauth_account, write_oauth_account, Account, AccountVault, PendingAdd,
    SavedLogin, ACCOUNT_COLORS,
};
use serde_json::{json, Map, Value};
use std::fs;

fn account(email: &str, color: &str) -> Account {
    Account {
        id: id_for(email),
        email: email.into(),
        organization_name: Some("Acme".into()),
        organization_id: Some(format!("org-{email}")),
        plan: Some("Max".into()),
        label: "مكتب".into(),
        color: color.into(),
        enabled: true,
        added_at: 5,
        last_used_at: None,
        limits: None,
        needs_login: false,
    }
}

fn login(token: &str) -> SavedLogin {
    let oauth: Map<String, Value> = json!({"emailAddress": "x@y.z"})
        .as_object()
        .cloned()
        .unwrap_or_default();
    SavedLogin {
        credentials: format!("{{\"token\":\"{token}\"}}"),
        oauth_account: oauth,
    }
}

#[test]
fn only_sixteen_lower_case_hex_digits_are_valid_ids() {
    assert!(validate_id("0123456789abcdef").is_ok());
    assert!(validate_id("0123456789ABCDEF").is_err());
    assert!(validate_id("0123456789abcdeg").is_err());
    assert!(validate_id("../../etc/passwd").is_err());
    assert!(validate_id("").is_err());
}

#[test]
fn the_vault_round_trips_public_metadata_and_an_encrypted_login() {
    let base = root("vault-round-trip");
    let mut vault = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    vault.load().expect("load");
    let saved = account("work@acme.com", "rose");
    vault.save(saved.clone(), &login("secret")).expect("save");
    let mut reopened = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    reopened.load().expect("reload");
    assert_eq!(reopened.accounts(), std::slice::from_ref(&saved));
    let read = reopened
        .read_login(&saved.id)
        .expect("read")
        .expect("present");
    assert_eq!(read, login("secret"));
    let index = fs::read_to_string(base.join("vault").join("index.json")).expect("index");
    assert!(!index.contains("secret"));
    assert!(index.contains("\"color\": \"rose\""));
    assert!(index.contains("\"organizationId\": \"org-work@acme.com\""));
}

#[test]
fn a_missing_login_file_reads_as_none_and_a_removed_account_loses_its_file() {
    let base = root("vault-missing");
    let mut vault = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    vault.load().expect("load");
    let saved = account("a@acme.com", "blue");
    vault.save(saved.clone(), &login("t")).expect("save");
    assert!(vault
        .read_login("0123456789abcdef")
        .expect("read")
        .is_none());
    vault.remove(&saved.id).expect("remove");
    assert!(!base
        .join("vault")
        .join(format!("{}.bin", saved.id))
        .exists());
    assert!(vault.find(&saved.id).is_none());
    vault
        .remove("0123456789abcdef")
        .expect("removing an unknown id is fine");
}

#[test]
fn a_decryption_failure_is_an_error_that_names_no_login_contents() {
    let base = root("vault-tamper");
    let mut vault = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    vault.load().expect("load");
    let saved = account("t@acme.com", "blue");
    vault.save(saved.clone(), &login("hidden")).expect("save");
    fs::write(
        base.join("vault").join(format!("{}.bin", saved.id)),
        b"not the format",
    )
    .expect("tamper");
    let error = vault.read_login(&saved.id).expect_err("must fail");
    assert!(!error.contains("hidden"));
}

#[test]
fn a_missing_or_broken_index_starts_empty_and_bad_entries_are_dropped() {
    let base = root("vault-sanitize");
    let dir = base.join("vault");
    fs::create_dir_all(&dir).expect("dir");
    let good = id_for("ok@acme.com");
    let index = json!({
        "version": 1,
        "accounts": [
            {"id": good, "email": "ok@acme.com", "color": "teal", "label": "A\nB"},
            {"id": good, "email": "dupe@acme.com"},
            {"id": "BAD", "email": "bad@acme.com"},
            {"id": "0123456789abcdef", "email": "   "},
            {"id": "fedcba9876543210", "email": "second@acme.com", "color": "unknown"}
        ],
        "pendingAdd": {"startedAt": 9, "replaceId": "nope", "previousId": good}
    });
    fs::write(dir.join("index.json"), index.to_string()).expect("index");
    let mut vault = AccountVault::new(&dir, FakeCipher { available: true });
    vault.load().expect("load");
    let emails: Vec<&str> = vault
        .accounts()
        .iter()
        .map(|item| item.email.as_str())
        .collect();
    assert_eq!(emails, vec!["ok@acme.com", "second@acme.com"]);
    assert_eq!(vault.accounts()[0].label, "");
    assert_eq!(vault.accounts()[0].color, "teal");
    assert_eq!(vault.accounts()[1].color, ACCOUNT_COLORS[4]);
    assert_eq!(
        vault.pending_add(),
        Some(&PendingAdd {
            started_at: 9,
            replace_id: None,
            previous_id: Some(good),
        })
    );

    let empty_dir = base.join("empty");
    let mut empty = AccountVault::new(&empty_dir, FakeCipher { available: true });
    empty.load().expect("load");
    assert!(empty.accounts().is_empty());
    fs::write(dir.join("index.json"), "{not json").expect("broken");
    let mut broken = AccountVault::new(&dir, FakeCipher { available: true });
    broken.load().expect("load");
    assert!(broken.accounts().is_empty());
}

#[test]
fn the_pending_add_marker_survives_a_reload() {
    let base = root("vault-pending");
    let mut vault = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    vault.load().expect("load");
    let pending = PendingAdd {
        started_at: 42,
        replace_id: Some(id_for("r@x.com")),
        previous_id: None,
    };
    vault.set_pending_add(Some(pending.clone())).expect("set");
    let mut reopened = AccountVault::new(&base.join("vault"), FakeCipher { available: true });
    reopened.load().expect("load");
    assert_eq!(reopened.pending_add(), Some(&pending));
    vault.set_pending_add(None).expect("clear");
    assert!(vault.pending_add().is_none());
}

#[test]
fn login_paths_use_the_dawsha_then_claude_overrides() {
    let home = std::path::Path::new(r"C:\Users\fake");
    let plain = login_paths(home, None, None);
    assert_eq!(plain.config_json, home.join(".claude.json"));
    assert_eq!(
        plain.credentials,
        home.join(".claude").join(".credentials.json")
    );
    let dir = std::path::Path::new(r"D:\cfg");
    let via_claude = login_paths(home, None, Some(dir));
    assert_eq!(via_claude.credentials, dir.join(".credentials.json"));
    let via_dawsha = login_paths(home, Some(dir), Some(home));
    assert_eq!(via_dawsha.config_json, dir.join(".claude.json"));
}

#[test]
fn blank_credential_files_read_as_none_and_writes_round_trip() {
    let base = root("login-creds");
    let path = base.join("nested").join(".credentials.json");
    assert_eq!(read_credentials(&path), None);
    write_credentials(&path, "   ").expect("write blank");
    assert_eq!(read_credentials(&path), None);
    write_credentials(&path, "opaque").expect("write");
    assert_eq!(read_credentials(&path).as_deref(), Some("opaque"));
}

#[cfg(unix)]
#[test]
fn secret_files_have_private_permissions_even_with_existing_temp_files() {
    use std::os::unix::fs::PermissionsExt;

    let base = root("private-files");
    let credentials = base.join(".credentials.json");
    let temp = credentials.with_extension("dawsha-tmp");
    fs::write(&temp, "old").expect("create temp credential");
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o644)).expect("set temp mode");
    write_credentials(&credentials, "fake").expect("write credentials");
    assert_eq!(
        fs::metadata(&credentials).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let folder = base.join("vault");
    fs::create_dir_all(&folder).expect("create vault");
    let saved = account("private@example.invalid", "blue");
    let temp = folder.join(format!("{}.tmp", saved.id));
    fs::write(&temp, "old").expect("create temp login");
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o644)).expect("set temp mode");
    let mut vault = AccountVault::new(&folder, FakeCipher { available: true });
    vault
        .save(saved.clone(), &login("fake"))
        .expect("save login");
    let path = folder.join(format!("{}.bin", saved.id));
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn oauth_writes_keep_every_other_key_and_removing_keeps_the_rest() {
    let base = root("login-config");
    let config = base.join(".claude.json");
    assert!(read_oauth_account(&config).is_none());
    write_oauth_account(&config, None).expect("removing from a missing config is fine");
    assert!(!config.exists());
    fs::write(
        &config,
        r#"{"projects":{"/x":true},"oauthAccount":{"emailAddress":"old"}}"#,
    )
    .expect("config");
    let new = json!({"emailAddress": "new@x.com"});
    write_oauth_account(&config, new.as_object()).expect("replace");
    let text: Value =
        serde_json::from_str(&fs::read_to_string(&config).expect("read")).expect("json");
    assert_eq!(text["projects"]["/x"], true);
    assert_eq!(text["oauthAccount"]["emailAddress"], "new@x.com");
    write_oauth_account(&config, None).expect("remove");
    let after: Value =
        serde_json::from_str(&fs::read_to_string(&config).expect("read")).expect("json");
    assert!(after.get("oauthAccount").is_none());
    assert_eq!(after["projects"]["/x"], true);
}

#[test]
fn a_config_that_is_not_an_object_is_left_alone() {
    let base = root("login-bad-config");
    let config = base.join(".claude.json");
    fs::write(&config, "[1,2]").expect("config");
    assert!(write_oauth_account(&config, json!({}).as_object()).is_err());
    assert_eq!(fs::read_to_string(&config).expect("read"), "[1,2]");
}
