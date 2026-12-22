mod common;

use common::{creds, id_for, Harness, FAR_FUTURE};
use dawsha_accounts::service::NO_KEYSTORE;
use dawsha_accounts::{
    AccountPatch, AccountVault, AccountsService, AccountsServiceDeps, FileCredentialStore,
    LimitWindow, StatusReading, ADD_TIMEOUT_MS, GUARD_MS,
};
use serde_json::json;
use std::fs;

fn saved_pair(h: &Harness, service: &mut AccountsService<common::FakeCipher, common::FakeHttp>) {
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save work");
    h.sign_in("me@gmail.com", "p1");
    service.save_current().expect("save personal");
}

#[test]
fn saves_the_current_login_encrypted_and_reports_it_active() {
    let h = Harness::new("save-current");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    let changed = service.save_current().expect("save should succeed");
    assert_eq!(changed.message.as_deref(), Some("Saved work@acme.com."));
    assert_eq!(changed.report.accounts.len(), 1);
    assert_eq!(changed.report.accounts[0].plan.as_deref(), Some("Max"));
    assert_eq!(changed.report.active_id, Some(id_for("work@acme.com")));
    for entry in fs::read_dir(h.vault_dir()).expect("vault exists") {
        let text = fs::read_to_string(entry.expect("entry").path()).unwrap_or_default();
        assert!(
            !text.contains("r-w1"),
            "no refresh token may sit in plain text"
        );
    }
    let index = fs::read_to_string(h.vault_dir().join("index.json")).expect("index exists");
    assert!(!index.contains("accessToken"));
}

#[test]
fn saving_again_reports_an_update() {
    let h = Harness::new("save-again");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    service.save_current().expect("first save");
    let again = service.save_current().expect("second save");
    assert_eq!(
        again.message.as_deref(),
        Some("Updated the saved login for work@acme.com.")
    );
    assert_eq!(again.report.accounts.len(), 1);
}

#[test]
fn refuses_to_save_when_the_keystore_cannot_encrypt() {
    let h = Harness::new("no-keystore");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(false, false);
    service.init().expect("init");
    assert_eq!(
        service.save_current().expect_err("must refuse"),
        NO_KEYSTORE
    );
    assert!(!h.vault_dir().exists());
}

#[test]
fn switching_swaps_the_credential_and_only_the_oauth_key() {
    let h = Harness::new("switch");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    let personal = id_for("me@gmail.com");
    service
        .switch_to(&id_for("work@acme.com"))
        .expect("move away first");
    let done = service.switch_to(&personal).expect("switch should succeed");
    assert_eq!(h.live_credentials(), Some(creds("p1", FAR_FUTURE)));
    assert_eq!(h.live_email().as_deref(), Some("me@gmail.com"));
    let config = h.config();
    assert_eq!(config["projects"]["/x"]["allowedTools"], json!([]));
    assert_eq!(config["numStartups"], 7);
    assert_eq!(done.report.active_id, Some(personal));
    assert_eq!(
        done.message.as_deref(),
        Some("Switched to me@gmail.com (Max).")
    );
}

#[test]
fn keeps_the_rotated_token_of_the_account_being_left() {
    let h = Harness::new("rotated");
    let mut service = h.service(true, false);
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save");
    h.sign_in("me@gmail.com", "p1");
    service.save_current().expect("save");
    let work = id_for("work@acme.com");
    let personal = id_for("me@gmail.com");
    service.switch_to(&work).expect("switch to work");
    fs::write(&h.paths.credentials, creds("w2", FAR_FUTURE)).expect("rotate");
    service.switch_to(&personal).expect("switch to personal");
    service.switch_to(&work).expect("switch back");
    assert_eq!(h.live_credentials(), Some(creds("w2", FAR_FUTURE)));
}

#[test]
fn puts_the_previous_login_back_when_the_new_one_cannot_be_written() {
    let h = Harness::new("rollback");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    service
        .switch_to(&id_for("work@acme.com"))
        .expect("switch to work");
    *h.refuse.borrow_mut() = Some("p1".to_string());
    let error = service
        .switch_to(&id_for("me@gmail.com"))
        .expect_err("the write must be refused");
    assert!(error.contains("previous login was put back"), "{error}");
    assert!(
        !error.contains("p1"),
        "the error must not carry login contents"
    );
    assert_eq!(h.live_credentials(), Some(creds("w1", FAR_FUTURE)));
    assert_eq!(h.live_email().as_deref(), Some("work@acme.com"));
}

#[test]
fn switching_to_the_active_account_changes_nothing() {
    let h = Harness::new("already-active");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    let done = service.switch_to(&id_for("me@gmail.com")).expect("no-op");
    assert_eq!(
        done.message.as_deref(),
        Some("me@gmail.com is already active.")
    );
}

#[test]
fn an_unknown_account_cannot_be_switched_to_or_removed() {
    let h = Harness::new("unknown");
    let mut service = h.service(true, false);
    service.init().expect("init");
    assert_eq!(
        service.switch_to("0123456789abcdef").expect_err("unknown"),
        "That account is no longer saved."
    );
    assert_eq!(
        service.remove("0123456789abcdef").expect_err("unknown"),
        "That account is no longer saved."
    );
    assert_eq!(
        service
            .update("0123456789abcdef", AccountPatch::default())
            .expect_err("unknown"),
        "That account is no longer saved."
    );
}

#[test]
fn update_changes_label_colour_and_enabled_and_reorder_moves_accounts() {
    let h = Harness::new("update-reorder");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    let work = id_for("work@acme.com");
    let personal = id_for("me@gmail.com");
    let done = service
        .update(
            &work,
            AccountPatch {
                label: Some("Office".into()),
                color: Some("rose".into()),
                enabled: Some(false),
            },
        )
        .expect("update");
    let account = done
        .report
        .accounts
        .iter()
        .find(|item| item.id == work)
        .expect("present");
    assert_eq!(account.label, "Office");
    assert_eq!(account.color, "rose");
    assert!(!account.enabled);
    let reordered = service
        .reorder(std::slice::from_ref(&personal))
        .expect("reorder");
    assert_eq!(reordered.report.accounts[0].id, personal);
    assert_eq!(reordered.report.accounts[1].id, work);
}

#[test]
fn removing_the_active_account_only_forgets_the_saved_copy() {
    let h = Harness::new("remove");
    let mut service = h.service(true, false);
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save");
    let done = service.remove(&id_for("work@acme.com")).expect("remove");
    assert!(done.report.accounts.is_empty());
    assert_eq!(
        done.message.as_deref(),
        Some("Removed work@acme.com from Dawsha.")
    );
    assert_eq!(h.live_credentials(), Some(creds("w1", FAR_FUTURE)));
    assert!(!h
        .vault_dir()
        .join(format!("{}.bin", id_for("work@acme.com")))
        .exists());
}

#[test]
fn an_add_moves_the_login_aside_and_saves_the_new_one_when_it_appears() {
    let h = Harness::new("add");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    let begun = service.begin_add(None).expect("begin");
    assert!(begun.report.pending_add.is_some());
    assert_eq!(h.live_credentials(), None);
    assert!(h.config().get("oauthAccount").is_none());
    assert_eq!(h.config()["numStartups"], 7);
    h.sign_in_with("me@gmail.com", "p1", h.config());
    let added = service
        .poll()
        .expect("poll")
        .expect("the add should finish");
    assert_eq!(added.email, "me@gmail.com");
    let report = service.report().expect("report");
    assert!(report.pending_add.is_none());
    assert_eq!(report.accounts.len(), 2);
    assert_eq!(report.active_id, Some(id_for("me@gmail.com")));
}

#[test]
fn refuses_to_move_a_live_login_when_its_identity_cannot_be_captured() {
    let h = Harness::new("add-unreadable-identity");
    h.sign_in("work@acme.com", "w1");
    let mut config = h.config();
    config["oauthAccount"] = json!({"organizationName": "missing email"});
    fs::write(&h.paths.config_json, config.to_string()).expect("malformed identity");
    let before_credentials = h.live_credentials();
    let before_config = fs::read_to_string(&h.paths.config_json).expect("config");
    let mut service = h.service(true, false);
    service.init().expect("init");

    let error = service
        .begin_add(None)
        .expect_err("identity capture must fail");

    assert!(error.contains("identity"), "{error}");
    assert_eq!(h.live_credentials(), before_credentials);
    assert_eq!(
        fs::read_to_string(&h.paths.config_json).expect("config"),
        before_config
    );
    assert!(service.report().expect("report").pending_add.is_none());
}

#[test]
fn cancelling_an_add_puts_the_previous_login_back() {
    let h = Harness::new("cancel-add");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    service.save_current().expect("save");
    service.begin_add(None).expect("begin");
    let done = service.cancel_add().expect("cancel");
    assert_eq!(
        done.message.as_deref(),
        Some("Adding was cancelled. Your previous login is back.")
    );
    assert_eq!(h.live_credentials(), Some(creds("w1", FAR_FUTURE)));
    assert_eq!(h.live_email().as_deref(), Some("work@acme.com"));
}

#[test]
fn an_add_that_nobody_finishes_is_undone_after_the_timeout() {
    let h = Harness::new("add-timeout");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    service.begin_add(None).expect("begin");
    h.clock.set(h.clock.get() + ADD_TIMEOUT_MS + 1);
    assert!(service.poll().expect("poll").is_none());
    assert!(service.report().expect("report").pending_add.is_none());
    assert_eq!(h.live_credentials(), Some(creds("w1", FAR_FUTURE)));
}

#[test]
fn a_second_add_is_refused_while_one_is_open() {
    let h = Harness::new("second-add");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    service.begin_add(None).expect("begin");
    assert_eq!(
        service.begin_add(None).expect_err("refused"),
        "An account is already being added. Finish or cancel it first."
    );
}

#[test]
fn a_session_that_writes_the_old_account_back_is_corrected_after_a_switch() {
    let h = Harness::new("guard");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    service.switch_to(&id_for("work@acme.com")).expect("switch");
    let mut config = h.config();
    config["oauthAccount"] = common::oauth("me@gmail.com");
    fs::write(&h.paths.config_json, config.to_string()).expect("stale session write");
    service.poll().expect("poll");
    assert_eq!(h.live_email().as_deref(), Some("work@acme.com"));
    h.clock.set(h.clock.get() + GUARD_MS + 1);
    let mut later = h.config();
    later["oauthAccount"] = common::oauth("me@gmail.com");
    fs::write(&h.paths.config_json, later.to_string()).expect("write after guard");
    service.poll().expect("poll after guard");
    assert_eq!(h.live_email().as_deref(), Some("me@gmail.com"));
}

#[test]
fn limits_reported_before_the_account_became_active_are_not_its_own() {
    let h = Harness::new("limits-active");
    let mut service = h.service(true, false);
    saved_pair(&h, &mut service);
    h.clock.set(h.clock.get() + 1000);
    service.switch_to(&id_for("work@acme.com")).expect("switch");
    let window = LimitWindow {
        key: "five_hour".into(),
        label: "5-hour".into(),
        percent: 40.0,
        resets_at: None,
    };
    let now = h.clock.get();
    service
        .record_status(&[StatusReading {
            received_at: now - 500,
            windows: vec![window.clone()],
        }])
        .expect("record");
    assert!(service.current_limits().is_none());
    service
        .record_status(&[StatusReading {
            received_at: now + 10,
            windows: vec![window],
        }])
        .expect("record");
    assert_eq!(
        service.current_limits().expect("own reading").windows[0].percent,
        40.0
    );
}

#[test]
fn the_saved_active_limits_reach_the_index_on_flush() {
    let h = Harness::new("flush");
    let mut service = h.service(true, false);
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save");
    let now = h.clock.get();
    service
        .record_status(&[StatusReading {
            received_at: now + 1,
            windows: vec![LimitWindow {
                key: "seven_day".into(),
                label: "Weekly".into(),
                percent: 12.0,
                resets_at: Some(now + 86_400_000),
            }],
        }])
        .expect("record");
    service.flush().expect("flush");
    let mut fresh = h.service(true, false);
    fresh.init().expect("init");
    let report = fresh.report().expect("report");
    let limits = report.accounts[0].limits.clone().expect("limits saved");
    assert_eq!(limits.windows[0].percent, 12.0);
}

#[test]
fn a_failed_vault_file_surfaces_as_an_error_not_a_silent_change() {
    let h = Harness::new("bad-index");
    fs::create_dir_all(h.vault_dir()).expect("vault folder");
    fs::create_dir_all(h.vault_dir().join("index.tmp")).expect("block the temp file");
    h.sign_in("work@acme.com", "w1");
    let mut service = h.service(true, false);
    service.init().expect("init");
    assert!(service.save_current().is_err());
}

#[test]
fn a_vault_read_back_keeps_the_organization_and_colour() {
    let h = Harness::new("roundtrip");
    h.sign_in("work@acme.com", "w1");
    let mut first = h.service(true, false);
    first.init().expect("init");
    first.save_current().expect("save");
    let mut vault = AccountVault::new(&h.vault_dir(), common::FakeCipher { available: true });
    vault.load().expect("load");
    let account = vault.find(&id_for("work@acme.com")).expect("saved");
    assert_eq!(
        account.organization_id.as_deref(),
        Some("org-work@acme.com")
    );
    assert_eq!(account.color, "blue");
    let rebuilt = AccountsService::new(AccountsServiceDeps {
        vault,
        store: Box::new(FileCredentialStore::new(&h.paths.credentials)),
        paths: h.paths.clone(),
        unsupported: None,
        usage: None::<common::FakeHttp>,
        api_base: None,
        now: Box::new(|| 0),
    });
    assert!(rebuilt.current_active_id().is_none());
}

#[test]
fn an_unknown_reply_from_the_network_does_not_change_stored_accounts() {
    let h = Harness::new("no-reply");
    h.http.replies.borrow_mut().push_back(None);
    let mut service = h.service(true, true);
    saved_pair(&h, &mut service);
    service.switch_to(&id_for("work@acme.com")).expect("switch");
    let changed = service.refresh_limits(true).expect("refresh");
    assert!(!changed);
}
