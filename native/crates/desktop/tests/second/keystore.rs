//! Keystore records stay in isolated temporary vault folders.

#![cfg(windows)]

use dawsha_accounts::{Account, AccountVault, Cipher, ElectronCipher, SavedLogin};
use dawsha_desktop::services::Keystore;
use serde_json::Map;
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dawsha-keystore-test-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated vault folder");
    root
}

fn account() -> Account {
    Account {
        id: "0123456789abcdef".into(),
        email: "fake@example.invalid".into(),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: "Fake account".into(),
        color: "teal".into(),
        enabled: true,
        added_at: 1,
        last_used_at: None,
        limits: None,
        needs_login: false,
    }
}

fn login() -> SavedLogin {
    SavedLogin {
        credentials: "made-up-test-login".into(),
        oauth_account: Map::new(),
    }
}

#[test]
fn missing_local_state_uses_dpapi_and_reads_its_tagged_record() {
    let root = scratch("native");
    let mut vault = AccountVault::new(&root.join("vault"), Keystore::open(&root));
    vault
        .save(account(), &login())
        .expect("save a fake login without Electron Local State");
    assert_eq!(
        vault
            .read_login("0123456789abcdef")
            .expect("read fake saved login")
            .expect("fake login exists"),
        login()
    );
    let cipher = Keystore::open(&root);
    assert!(cipher.available());
    let record = cipher
        .encrypt(b"made-up-test-login")
        .expect("DPAPI encrypts a fake login");
    assert!(record.starts_with(b"DWSHDPAPI1"));
    assert_eq!(
        cipher.decrypt(&record).expect("read tagged DPAPI record"),
        b"made-up-test-login"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn damaged_local_state_refuses_to_save_and_keeps_the_existing_vault_bytes() {
    let root = scratch("damaged");
    fs::write(root.join("Local State"), "not valid json").expect("write damaged fake key file");
    let vault_folder = root.join("vault");
    fs::create_dir_all(&vault_folder).expect("create fake vault");
    let old = b"existing encrypted login bytes";
    let login_path = vault_folder.join("0123456789abcdef.bin");
    fs::write(&login_path, old).expect("write existing fake login record");
    let mut vault = AccountVault::new(&vault_folder, Keystore::open(&root));
    assert!(vault.read_login("0123456789abcdef").is_err());
    assert_eq!(fs::read(&login_path).expect("bad login remains"), old);
    assert!(vault.save(account(), &login()).is_err());
    assert_eq!(fs::read(login_path).expect("read preserved login"), old);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn existing_electron_format_record_still_opens_with_the_local_state_key() {
    let root = scratch("electron");
    let key = [37_u8; 32];
    let protected = dawsha_winsafe::protect(&key).expect("protect fake Electron key");
    let mut wrapped = b"DPAPI".to_vec();
    wrapped.extend_from_slice(&protected);
    fs::write(
        root.join("Local State"),
        format!(
            "{{\"os_crypt\":{{\"encrypted_key\":\"{}\"}}}}",
            base64(&wrapped)
        ),
    )
    .expect("write fake Electron Local State");
    let electron = ElectronCipher::from_user_data(&root).expect("read fake Electron key");
    let old_record = electron
        .encrypt(b"made-up-electron-login")
        .expect("encrypt legacy Electron record");
    assert!(old_record.starts_with(b"v10"));
    let native = Keystore::open(&root);
    let new_record = native
        .encrypt(b"made-up-new-electron-login")
        .expect("write Electron-compatible record");
    assert!(new_record.starts_with(b"v10"));
    assert_eq!(
        native.decrypt(&old_record).expect("decrypt legacy record"),
        b"made-up-electron-login"
    );
    let _ = fs::remove_dir_all(root);
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    for chunk in bytes.chunks(3) {
        let first = usize::from(chunk[0]);
        let second = chunk.get(1).map_or(0, |byte| usize::from(*byte));
        let third = chunk.get(2).map_or(0, |byte| usize::from(*byte));
        let value = (first << 16) | (second << 8) | third;
        output.push(char::from(ALPHABET[(value >> 18) & 0x3f]));
        output.push(char::from(ALPHABET[(value >> 12) & 0x3f]));
        output.push(if chunk.len() > 1 {
            char::from(ALPHABET[(value >> 6) & 0x3f])
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            char::from(ALPHABET[value & 0x3f])
        } else {
            '='
        });
    }
    output
}
