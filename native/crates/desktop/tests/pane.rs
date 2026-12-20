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
