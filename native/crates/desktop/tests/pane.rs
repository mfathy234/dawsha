use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::pane::{display_line, kind_of, name_panes, Kind, Pane};

fn snap(id: u64) -> Snapshot {
    Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 10,
        rows: 1,
        lines: vec![String::new()],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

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
}

#[test]
fn claude_rows_go_back_to_reading_order_for_the_shaper() {
    let logical = "مرحبا بالعالم";
    let visual = dawsha_terminal::bidi::visual_from_logical(logical);
    assert_eq!(display_line(&visual, true), logical);
    assert_eq!(display_line(logical, false), logical);
}

#[test]
fn names_number_repeats_in_session_order() {
    let mut panes = vec![
        Pane::new(snap(5), Kind::Claude),
        Pane::new(snap(2), Kind::Claude),
        Pane::new(snap(3), Kind::Shell),
        Pane::new(snap(9), Kind::Claude),
    ];
    name_panes(&mut panes);
    let names: Vec<&str> = panes.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Claude Code 2", "Claude Code", "Shell", "Claude Code 3"]
    );
}

#[test]
fn shells_and_ended_sessions_have_no_activity() {
    use dawsha_desktop::pane::{read_activity, waiting_count};
    let snapshot = dawsha_core::snapshot::Snapshot {
        session: dawsha_core::ids::SessionId(1),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec!["PS C:\\> ".into(), String::new()],
        styles: vec![],
        cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
    };
    let shell = Pane::new(snapshot.clone(), Kind::Shell);
    assert_eq!(read_activity(&shell, &[]), None);
    let mut ended = Pane::new(snapshot, Kind::Claude);
    ended.exit = Some(Some(0));
    assert_eq!(read_activity(&ended, &[]), None);
    assert_eq!(waiting_count(&[shell, ended]), 0);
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
        rows: screen.len() as u16,
        lines: screen.iter().map(|s| s.to_string()).collect(),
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
