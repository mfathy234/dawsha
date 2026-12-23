#![cfg(windows)]

use dawsha_accounts::cipher::{encode_base64, local_state_path};
use dawsha_accounts::{Cipher, LocalStateCipher};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn user_data(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-cipher-{}-{name}", crate::support::unique()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp folder");
    dir
}

/// Writes a Dawsha 1 Local State whose key is a fresh random 32-byte key protected by DPAPI on this machine.
fn write_local_state(dir: &std::path::Path) -> [u8; 32] {
    let mut key = [0u8; 32];
    getrandom::getrandom(&mut key).expect("random key");
    let protected = dawsha_winsafe::protect(&key).expect("DPAPI should protect the test key");
    let mut wrapped = b"DPAPI".to_vec();
    wrapped.extend_from_slice(&protected);
    let state = json!({"os_crypt": {"encrypted_key": encode_base64(&wrapped)}});
    fs::write(local_state_path(dir), state.to_string()).expect("Local State");
    key
}

#[test]
fn dawsha_1_cipher_round_trips_a_login_with_a_dpapi_protected_key() {
    let dir = user_data("round-trip");
    write_local_state(&dir);
    let cipher = LocalStateCipher::from_user_data(&dir).expect("Local State should open");
    assert!(cipher.available());
    let plain = br#"{"credentials":"{\"claudeAiOauth\":{}}","oauthAccount":{}}"#;
    let sealed = cipher.encrypt(plain).expect("encrypt");
    assert!(sealed.starts_with(b"v10"));
    assert!(!sealed.windows(plain.len()).any(|window| window == plain));
    assert_eq!(cipher.decrypt(&sealed).expect("decrypt"), plain);
    let mut tampered = sealed.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    assert!(cipher.decrypt(&tampered).is_err());
}

#[test]
fn a_missing_or_malformed_local_state_is_an_error_without_a_path_leak() {
    let dir = user_data("missing");
    let missing = LocalStateCipher::from_user_data(&dir)
        .err()
        .unwrap_or_default();
    assert_eq!(missing, "Dawsha 1's Local State file could not be read.");
    fs::write(local_state_path(&dir), "{}").expect("empty state");
    let no_key = LocalStateCipher::from_user_data(&dir)
        .err()
        .unwrap_or_default();
    assert_eq!(no_key, "Dawsha 1's saved account key is missing.");
    fs::write(
        local_state_path(&dir),
        json!({"os_crypt": {"encrypted_key": encode_base64(b"NOTDP")}}).to_string(),
    )
    .expect("bad state");
    let unsupported = LocalStateCipher::from_user_data(&dir)
        .err()
        .unwrap_or_default();
    assert_eq!(
        unsupported,
        "Dawsha 1's saved account key has an unsupported format."
    );
}

#[test]
fn a_ciphertext_from_another_format_is_refused() {
    let dir = user_data("format");
    write_local_state(&dir);
    let cipher = LocalStateCipher::from_user_data(&dir).expect("opens");
    assert!(cipher.decrypt(b"short").is_err());
    assert!(cipher.decrypt(&[b'x'; 40]).is_err());
}
