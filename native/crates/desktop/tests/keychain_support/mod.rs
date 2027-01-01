//! A keychain of the tests' own, in the home folder cargo gives them, so the person's login keychain is never used.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Once;

static READY: Once = Once::new();

/// Makes and unlocks the test keychain. Fails rather than touch a real home folder.
pub fn ready() {
    READY.call_once(|| {
        let home = PathBuf::from(std::env::var_os("HOME").expect("home folder"));
        assert!(
            home.ends_with("target/test-home/home"),
            "run these tests through cargo, which gives them their own home folder"
        );
        let folder = home.join("Library/Keychains");
        std::fs::create_dir_all(&folder).expect("keychain folder");
        let keychain = folder.join("login.keychain-db");
        let security = |args: &[&str]| {
            Command::new("/usr/bin/security")
                .args(args)
                .arg(&keychain)
                .output()
                .is_ok_and(|output| output.status.success())
        };
        let unlock = ["unlock-keychain", "-p", "test"];
        // On a new machine macOS can make this keychain first, with a password of its own.
        if keychain.exists() && !security(&unlock) {
            assert!(security(&["delete-keychain"]), "delete-keychain");
        }
        if !keychain.exists() {
            assert!(
                security(&["create-keychain", "-p", "test"]),
                "create-keychain"
            );
        }
        assert!(security(&unlock), "unlock-keychain");
    });
}
