//! End to end through the real supervisor program: shells and the coding agents run in its PTYs, a
//! window reconnects and still sees them. Needs the agent CLIs installed, so it is ignored by default:
//!   cargo test -p dawsha-supervisor --test agents -- --ignored --nocapture
#[cfg(not(windows))]
use crate::common::one_line;
use crate::common::{pump_until, spawn, Screens, Supervisor};

#[test]
#[ignore = "needs claude, codex and agy installed"]
fn shells_and_agents_run_and_survive_a_reconnect() {
    let sup = Supervisor::start();
    let mut conn = sup.connect();
    let mut screens = Screens::default();

    #[cfg(not(windows))]
    let runs = [
        ("shell", "echo shell-''ok; sleep 60"),
        ("claude", "claude --version; sleep 60"),
        ("codex", "codex --version; sleep 60"),
        ("agy", "agy --version; sleep 60"),
    ]
    .map(|(name, line)| (name, one_line(line)));
    #[cfg(windows)]
    let runs = [
        (
            "shell",
            &[
                "powershell.exe",
                "-NoLogo",
                "-NoProfile",
                "-Command",
                "Write-Output ('shell-' + 'ok'); Start-Sleep 60",
            ][..],
        ),
        (
            "claude",
            &[
                "cmd.exe",
                "/c",
                "claude --version & ping -n 60 127.0.0.1 >nul",
            ][..],
        ),
        (
            "codex",
            &[
                "cmd.exe",
                "/c",
                "codex --version & ping -n 60 127.0.0.1 >nul",
            ][..],
        ),
        (
            "agy",
            &["cmd.exe", "/c", "agy --version & ping -n 60 127.0.0.1 >nul"][..],
        ),
    ];
    for (i, (name, command)) in runs.iter().enumerate() {
        spawn(&mut conn, command);
        let shown = pump_until(&mut conn, &mut screens, 45, |s| {
            s.1.get(i).is_some_and(|id| {
                let t = s.text(*id);
                if *name == "shell" {
                    t.contains("shell-ok")
                } else {
                    t.chars().any(|c| c.is_ascii_digit()) && t.contains('.')
                }
            })
        });
        let text = screens
            .1
            .get(i)
            .map(|id| screens.text(*id))
            .unwrap_or_default();
        println!("--- {name}\n{}", text.trim());
        assert!(shown, "{name} printed nothing recognisable");
    }

    // The window goes away and a new one connects: every session is still there with its screen.
    drop(conn);
    let mut again = sup.connect();
    let mut seen = Screens::default();
    let all = pump_until(&mut again, &mut seen, 15, |s| s.1.len() == runs.len());
    assert!(
        all,
        "after reconnect saw {} of {} sessions",
        seen.1.len(),
        runs.len()
    );
    assert!(
        seen.0
            .values()
            .any(|s| s.lines.iter().any(|l| l.contains("shell-ok"))),
        "shell screen survived"
    );
    println!("--- reconnect: {} sessions restored", seen.1.len());
}
