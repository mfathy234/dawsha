//! A keychain of the tests' own, in the home folder cargo gives them, so the person's login keychain is never used.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Once;

static READY: Once = Once::new();

/// Makes a new test keychain. Fails rather than touch a real home folder.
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
        // A new keychain is unlocked. macOS 26.7 refuses the password of a login keychain it did not make itself,
        // so one from an earlier run could not be unlocked again.
        if keychain.exists() {
            assert!(security(&["delete-keychain"]), "delete-keychain");
        }
        assert!(
            security(&["create-keychain", "-p", "test"]),
            "create-keychain"
        );
    });
}
