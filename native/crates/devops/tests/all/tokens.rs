//! Encrypted DevOps token store: round trip, missing files, removal and the hashed file name.

use dawsha_accounts::cipher::Cipher;
use dawsha_devops::tokens::{token_path, DevopsTokens};
use std::fs;
use std::path::PathBuf;

struct Reverse;

impl Cipher for Reverse {
    fn available(&self) -> bool {
        true
    }
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.iter().rev().copied().collect())
    }
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(ciphertext.iter().rev().copied().collect())
    }
}

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "dawsha-devops-tokens-{}-{name}",
        crate::support::unique()
    ))
}

#[test]
fn saves_reads_and_removes_a_token_without_leaving_temp_files() {
    let dir = folder("round");
    let _ = fs::remove_dir_all(&dir);
    let cipher = Reverse;
    let store = DevopsTokens::new(dir.clone(), &cipher);
    assert_eq!(store.get("github", "github.com"), Ok(None));
    store
        .set("github", "github.com", "ghp_example")
        .expect("saved");
    assert_eq!(
        store.get("github", "github.com"),
        Ok(Some("ghp_example".to_owned()))
    );
    let raw = fs::read(token_path(&dir, "github", "github.com")).expect("file");
    assert_ne!(raw, b"ghp_example".to_vec());
    let names: Vec<String> = fs::read_dir(&dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1);
    store.remove("github", "github.com").expect("removed");
    store
        .remove("github", "github.com")
        .expect("missing is fine");
    assert_eq!(store.get("github", "github.com"), Ok(None));
    let _ = fs::remove_dir_all(&dir);
}
