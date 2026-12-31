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
        let security = |verb: &str| {
            let status = Command::new("/usr/bin/security")
                .args([verb, "-p", "test"])
                .arg(&keychain)
                .status();
            assert!(status.is_ok_and(|status| status.success()), "{verb}");
        };
        if !keychain.exists() {
            security("create-keychain");
        }
        security("unlock-keychain");
    });
}
