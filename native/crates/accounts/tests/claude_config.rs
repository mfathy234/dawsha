mod common;

use common::root;
use dawsha_accounts::claude_config::{read_snapshot, save_atomically};
use dawsha_accounts::{read_oauth_account, write_oauth_account, write_oauth_account_observing};
use serde_json::{json, Value};
use std::fs;

const CHANGED: &str = "The file changed while Dawsha was saving. Nothing was written; try again.";
const KEPT_CHANGING: &str = "Claude kept changing its config file, so the switch was not finished.";
const LEFT_ALONE: &str = "Claude’s config file could not be read, so it was left alone.";

#[test]
fn a_save_is_refused_when_the_file_changed_after_the_snapshot() {
    let base = root("claude-config-changed");
    let path = base.join(".claude.json");
    fs::write(&path, r#"{"a":1}"#).expect("config");
    let snapshot = read_snapshot(&path).expect("snapshot");
    fs::write(&path, r#"{"a":1,"b":"claude wrote this"}"#).expect("claude's write");
    let error = save_atomically(&path, r#"{"a":2}"#, &snapshot).expect_err("refused");
    assert_eq!(error, CHANGED);
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        r#"{"a":1,"b":"claude wrote this"}"#
    );
    assert!(!base.join(".claude.json.dawsha-tmp").exists());
}

#[test]
fn a_save_keeps_a_backup_of_the_previous_file() {
    let base = root("claude-config-backup");
    let path = base.join(".claude.json");
    fs::write(&path, r#"{"a":1}"#).expect("config");
    let snapshot = read_snapshot(&path).expect("snapshot");
    save_atomically(&path, r#"{"a":2}"#, &snapshot).expect("save");
    assert_eq!(fs::read_to_string(&path).expect("read"), r#"{"a":2}"#);
    assert_eq!(
        fs::read_to_string(base.join(".claude.json.dawsha-bak")).expect("backup"),
        r#"{"a":1}"#
    );
}

#[test]
fn a_missing_or_oversized_file_has_no_snapshot_and_a_missing_file_cannot_be_saved() {
    let base = root("claude-config-missing");
    let path = base.join(".claude.json");
    assert!(read_snapshot(&path).is_none());
    assert!(read_snapshot(&base).is_none());
    fs::write(&path, "{}").expect("config");
    let snapshot = read_snapshot(&path).expect("snapshot");
    fs::remove_file(&path).expect("remove");
    assert!(save_atomically(&path, "{}", &snapshot).is_err());
}

#[test]
fn a_change_made_between_read_and_save_is_kept_and_the_write_is_retried() {
    let base = root("claude-config-retry");
    let path = base.join(".claude.json");
    fs::write(
        &path,
        r#"{"projects":{"/x":true},"oauthAccount":{"emailAddress":"old@x.com"}}"#,
    )
    .expect("config");
    let new = json!({"emailAddress": "new@x.com"});
    let mut attempts = Vec::new();
    write_oauth_account_observing(&path, new.as_object(), &mut |attempt| {
        attempts.push(attempt);
        if attempt == 0 {
            fs::write(
                &path,
                r#"{"projects":{"/x":true,"/new":true},"oauthAccount":{"emailAddress":"old@x.com"},"numStartups":7}"#,
            )
            .expect("claude's write");
        }
    })
    .expect("retried write");
    assert_eq!(attempts, vec![0, 1]);
    let after: Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
    assert_eq!(after["projects"]["/x"], true);
    assert_eq!(after["projects"]["/new"], true);
    assert_eq!(after["numStartups"], 7);
    assert_eq!(after["oauthAccount"]["emailAddress"], "new@x.com");
}

#[test]
fn retries_give_up_with_the_electron_error_and_leave_claudes_last_write() {
    let base = root("claude-config-give-up");
    let path = base.join(".claude.json");
    fs::write(&path, r#"{"oauthAccount":{"emailAddress":"old@x.com"}}"#).expect("config");
    let new = json!({"emailAddress": "new@x.com"});
    let mut attempts = 0;
    let error = write_oauth_account_observing(&path, new.as_object(), &mut |attempt| {
        attempts += 1;
        let padding = "x".repeat(attempt as usize + 1);
        fs::write(&path, format!(r#"{{"claude":"{padding}"}}"#)).expect("claude's write");
    })
    .expect_err("gives up");
    assert_eq!(error, KEPT_CHANGING);
    assert_eq!(attempts, 6);
    let last_claude_write = format!(r#"{{"claude":"{}"}}"#, "x".repeat(6));
    assert_eq!(fs::read_to_string(&path).expect("read"), last_claude_write);
}

#[test]
fn key_order_and_two_space_indent_are_kept_on_replace_and_remove() {
    let base = root("claude-config-order");
    let path = base.join(".claude.json");
    fs::write(
        &path,
        "{\n  \"z\": 1,\n  \"oauthAccount\": {\n    \"emailAddress\": \"old@x.com\"\n  },\n  \"a\": 2\n}",
    )
    .expect("config");
    let new = json!({"emailAddress": "new@x.com"});
    write_oauth_account(&path, new.as_object()).expect("replace");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "{\n  \"z\": 1,\n  \"oauthAccount\": {\n    \"emailAddress\": \"new@x.com\"\n  },\n  \"a\": 2\n}"
    );
    write_oauth_account(&path, None).expect("remove");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "{\n  \"z\": 1,\n  \"a\": 2\n}"
    );
    assert!(read_oauth_account(&path).is_none());
}

#[test]
fn a_missing_config_is_created_only_when_there_is_an_account_to_write() {
    let base = root("claude-config-create");
    let path = base.join("nested").join(".claude.json");
    write_oauth_account(&path, None).expect("removing from nothing");
    assert!(!path.exists());
    let oauth = json!({"emailAddress": "me@x.com"});
    write_oauth_account(&path, oauth.as_object()).expect("create");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "{\n  \"oauthAccount\": {\n    \"emailAddress\": \"me@x.com\"\n  }\n}"
    );
}

#[test]
fn an_arabic_folder_and_organization_name_round_trip() {
    let base = root("claude-config-عربي");
    let path = base.join(".claude.json");
    let oauth = json!({"emailAddress": "me@x.com", "organizationName": "شركة دوشا"});
    write_oauth_account(&path, oauth.as_object()).expect("write");
    let back = read_oauth_account(&path).expect("read back");
    assert_eq!(back["organizationName"], "شركة دوشا");
}

#[test]
fn an_unparseable_config_is_left_alone() {
    let base = root("claude-config-invalid");
    let path = base.join(".claude.json");
    fs::write(&path, "{nope").expect("config");
    let oauth = json!({"emailAddress": "me@x.com"});
    assert_eq!(
        write_oauth_account(&path, oauth.as_object()).expect_err("refused"),
        LEFT_ALONE
    );
    assert_eq!(fs::read_to_string(&path).expect("read"), "{nope");
}
