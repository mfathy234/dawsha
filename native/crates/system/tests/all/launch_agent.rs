//! The macOS login file is made on request only, names the app where it is now, and is valid for macOS.

use dawsha_system::launch_agent::{file, plist, read, write};
use std::path::PathBuf;

const LABEL: &str = "io.github.example.app";
const APP: &str = "/Applications/Dawsha.app";

/// A LaunchAgents folder that does not exist yet and goes away with the test.
struct Agents(PathBuf);

impl Agents {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("dawsha-agents-{name}-{}", std::process::id()));
        Self(root.join("LaunchAgents"))
    }
}

impl Drop for Agents {
    fn drop(&mut self) {
        let _ = self.0.parent().map(std::fs::remove_dir_all);
    }
}

#[test]
fn reading_makes_nothing_and_a_change_makes_and_removes_one_file() {
    let agents = Agents::new("change");
    assert_eq!(read(&agents.0, LABEL, APP), Ok(false));
    assert!(!agents.0.exists());
    assert_eq!(write(&agents.0, LABEL, APP, true), Ok(true));
    assert_eq!(read(&agents.0, LABEL, APP), Ok(true));
    assert_eq!(write(&agents.0, LABEL, APP, false), Ok(false));
    assert!(!file(&agents.0, LABEL).exists());
    assert_eq!(write(&agents.0, LABEL, APP, false), Ok(false));
}

#[test]
fn an_entry_for_a_moved_app_is_off_until_it_is_turned_on_again() {
    let agents = Agents::new("moved");
    write(&agents.0, LABEL, "/Users/me/Downloads/Dawsha.app", true).expect("the old place");
    assert_eq!(read(&agents.0, LABEL, APP), Ok(false));
    assert_eq!(write(&agents.0, LABEL, APP, true), Ok(true));
}

#[test]
fn the_text_opens_the_app_at_login_and_escapes_its_path() {
    let text = plist(LABEL, "/Users/me/A & <B>/Dawsha.app");
    assert!(text.contains("<string>/usr/bin/open</string>"));
    assert!(text.contains("<string>/Users/me/A &amp; &lt;B&gt;/Dawsha.app</string>"));
    assert!(text.contains("<key>RunAtLoad</key><true/>"));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_reads_the_file_as_written() {
    let agents = Agents::new("plutil");
    let app = "/Users/me/A & <B>/Dawsha.app";
    write(&agents.0, LABEL, app, true).expect("written");
    let value = |key: &str, file: &std::path::Path| {
        let output = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(file)
            .output()
            .expect("plutil runs");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    let file = file(&agents.0, LABEL);
    assert_eq!(value("Label", &file), LABEL);
    assert_eq!(value("ProgramArguments.0", &file), "/usr/bin/open");
    assert_eq!(value("ProgramArguments.1", &file), app);
    assert_eq!(value("RunAtLoad", &file), "true");
}
