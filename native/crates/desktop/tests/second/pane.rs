use dawsha_desktop::pane::{kind_of, Kind, Pane};

#[test]
fn kinds_come_from_the_launched_program_only() {
    assert_eq!(kind_of("cmd.exe /k claude"), Kind::Claude);
    assert_eq!(kind_of("cmd.exe /k C:\\tools\\claude.cmd"), Kind::Claude);
    assert_eq!(kind_of("cmd.exe /k codex"), Kind::Codex);
    assert_eq!(kind_of("cmd.exe /k agy"), Kind::Antigravity);
    assert_eq!(kind_of("powershell.exe -NoLogo"), Kind::Shell);
    assert_eq!(kind_of("C:\\Temp\\claude\\s\\shell.cmd"), Kind::Shell);
    assert_eq!(kind_of("cmd.exe /k claudette"), Kind::Shell);
    assert_eq!(kind_of(""), Kind::Shell);
    let spaced =
        "C:\\Users\\Ana Lee\\.local\\bin\\claude.exe --mcp-config=C:\\Users\\Ana Lee\\x.json";
    assert_eq!(kind_of(spaced), Kind::Claude);
    let script = "cmd.exe /d /c call C:\\Users\\Ana Lee\\npm\\codex.cmd resume 1";
    assert_eq!(kind_of(script), Kind::Codex);
    let pwsh = "C:\\Program Files\\PowerShell\\7\\pwsh.exe -NoLogo";
    assert_eq!(kind_of(pwsh), Kind::Shell);
    // What an agent is typed must never reach a live prompt, so a tab left open after an update is a shell.
    assert_eq!(kind_of("cmd.exe /d /k claude update"), Kind::Shell);
}

#[test]
fn a_claude_permission_prompt_counts_as_waiting() {
    use dawsha_desktop::pane::{read_activity, waiting_count};
    let screen = [
        "╭──────────────────────────────────────────╮",
        "│ Bash command                             │",
        "│                                          │",
        "│   rm -rf build                           │",
        "│                                          │",
        "│ Do you want to proceed?                  │",
        "│ ❯ 1. Yes                                 │",
        "│   2. Yes, and don't ask again            │",
        "│   3. No, and tell Claude what to do      │",
        "╰──────────────────────────────────────────╯",
    ];
    let snapshot = dawsha_core::snapshot::Snapshot {
        session: dawsha_core::ids::SessionId(2),
        generation: 1,
        seq: 0,
        cols: 44,
        rows: screen.len() as u16 + 30,
        // A fresh agent draws at the top of a tall pane, far above its last row.
        lines: screen
            .iter()
            .map(|s| s.to_string())
            .chain(std::iter::repeat_n(String::new(), 30))
            .collect(),
        styles: vec![],
        cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Claude);
    pane.activity = read_activity(&pane, &[]);
    assert_eq!(
        pane.activity,
        Some(dawsha_status::rules::RuleState::Blocked)
    );
    assert_eq!(waiting_count(&[pane]), 1);
}

#[test]
fn codex_beside_a_second_column_counts_as_working() {
    let rows = [
        "• Waiting for 2 agents",
        "",
        "• Working (11s • esc t…",
        "",
        "› Ask Codex to do anyt…",
    ];
    let lines: Vec<String> = rows
        .into_iter()
        .chain(std::iter::repeat_n("", 40))
        .map(|row| format!("{row:<24}│ "))
        .collect();
    let snapshot = dawsha_core::snapshot::Snapshot {
        session: dawsha_core::ids::SessionId(3),
        generation: 1,
        seq: 0,
        cols: 60,
        rows: lines.len() as u16,
        lines,
        styles: vec![],
        cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
    };
    assert_eq!(
        dawsha_desktop::pane::read_activity(&Pane::new(snapshot, Kind::Codex), &[]),
        Some(dawsha_status::rules::RuleState::Working)
    );
}
