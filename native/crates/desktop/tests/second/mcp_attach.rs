//! The Missions MCP server's start arguments reach an agent started by a script (`.cmd` on Windows) whole, also from folders with spaces.

use dawsha_desktop::mcp_attach::{args, prepare};
use dawsha_desktop::pane::Kind;
use std::process::Command;

#[test]
fn the_entry_reaches_a_script_and_claudes_file_names_the_server() {
    let folder = std::env::temp_dir().join(format!("dawsha mcp attach {}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let program = folder.join("dawsha.exe");
    std::fs::write(&program, b"x").expect("program");
    let entry = prepare(&folder, program.clone()).expect("prepared");
    let config: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&entry.claude_config).expect("config file"))
            .expect("JSON");
    let server = &config["mcpServers"]["dawsha-missions"];
    assert_eq!(server["command"], program.to_string_lossy().as_ref());
    assert_eq!(server["args"][0], "--missions-mcp");

    #[cfg(windows)]
    std::fs::write(folder.join("echoargs.cmd"), "@echo %*\r\n").expect("script");
    #[cfg(unix)]
    std::fs::write(folder.join("echoargs.sh"), "printf '%s\\n' \"$@\"\n").expect("script");
    for kind in [Kind::Claude, Kind::Codex] {
        let extra = args(&entry, kind);
        assert!(!extra.is_empty());
        let (shell, script): (&str, &[&str]) = if cfg!(windows) {
            ("cmd.exe", &["/c", ".\\echoargs.cmd"])
        } else {
            ("/bin/sh", &["./echoargs.sh"])
        };
        let out = Command::new(shell)
            .args(script)
            .args(&extra)
            .current_dir(&folder)
            .output()
            .expect("run the script");
        // A Unix script gets each argument as it was sent.
        #[cfg(unix)]
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            extra.join("\n") + "\n"
        );
        let text = String::from_utf8_lossy(&out.stdout).replace('"', "");
        for wanted in &extra {
            assert!(text.contains(wanted.as_str()), "{wanted} in {text}");
        }
    }
    assert!(args(&entry, Kind::Shell).is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}
