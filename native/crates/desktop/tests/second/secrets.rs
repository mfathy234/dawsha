//! Integration tests for the native window's shared DPAPI secret store.

use dawsha_db::connection_store::SecretStore as DatabaseSecretStore;
use dawsha_desktop::secrets::WindowsSecretStore;
use dawsha_devtools::SecretStore as ToolSecretStore;
use dawsha_http::{MachineCipher, SecretProvider};

fn test_folder(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dawsha-secrets-{label}-{}", std::process::id()))
}

#[test]
fn windows_secret_store_keeps_names_as_files_and_round_trips_fake_data() {
    let folder = test_folder("roundtrip");
    let mut store = WindowsSecretStore::new(folder.clone());
    if dawsha_winsafe::protect(b"probe").is_err() {
        assert!(store
            .save("test-key", "aes-256-gcm", b"fake secret")
            .is_err());
        assert!(!folder.exists());
        return;
    }
    store
        .save("test/key", "aes-256-gcm", b"fake secret")
        .expect("save");
    assert_eq!(
        store.load("test/key").expect("load").as_deref(),
        Some(&b"fake secret"[..])
    );
    assert_eq!(
        DatabaseSecretStore::open(
            &store,
            &DatabaseSecretStore::seal(&store, "fake").expect("seal")
        )
        .expect("open"),
        "fake"
    );
    assert_eq!(
        SecretProvider::get(&store, "scope", "key").expect("get"),
        None
    );
    SecretProvider::set(&store, "scope", "key", "fake value").expect("set");
    assert_eq!(
        SecretProvider::get(&store, "scope", "key")
            .expect("get")
            .as_deref(),
        Some("fake value")
    );
    store.delete("test/key").expect("delete");
    assert_eq!(store.load("test/key").expect("missing key"), None);
    store
        .save(r"C:\saved\secret", "aes-256-gcm", b"fake path secret")
        .expect("save Windows-style key name");
    assert_eq!(
        store
            .load(r"C:\saved\secret")
            .expect("load Windows-style key name")
            .as_deref(),
        Some(&b"fake path secret"[..])
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn machine_cipher_round_trips_fake_data_or_reports_platform_unavailability() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let store = WindowsSecretStore::new(test_folder("cipher"));
    match store.encrypt(b"fake machine state") {
        Ok(ciphertext) => assert_eq!(
            store.decrypt(&ciphertext).expect("decrypt"),
            b"fake machine state"
        ),
        Err(error) => assert!(error.contains("Windows")),
    }
}
