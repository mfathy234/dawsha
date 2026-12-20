//! One terminal pane as the window sees it: the screen, what runs in it and the user's view of it.

use crate::selection::Selection;
use dawsha_core::snapshot::Snapshot;

/// What runs in a pane, decided by the launched program's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Shell,
    Claude,
    Codex,
    Antigravity,
}

impl Kind {
    /// The name shown for this kind.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Shell => "Shell",
            Kind::Claude => "Claude Code",
            Kind::Codex => "Codex",
            Kind::Antigravity => "Antigravity",
        }
    }

    /// Claude Code lays out right-to-left text itself and prints it in visual order.
    pub fn prints_visual_order(self) -> bool {
        self == Kind::Claude
    }
}

/// The kind of program a session runs. Only the launched program counts (after `cmd.exe /k` or
/// `/c`), not folder names in its path.
pub fn kind_of(command: &str) -> Kind {
    let stem = |t: &str| {
        let name = t
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(t)
            .to_ascii_lowercase();
        name.split('.').next().unwrap_or_default().to_string()
    };
    match command
        .split_whitespace()
        .find(|t| !t.starts_with('/') && stem(t) != "cmd")
        .map(stem)
        .as_deref()
    {
        Some("claude") => Kind::Claude,
        Some("codex") => Kind::Codex,
        Some("agy" | "antigravity") => Kind::Antigravity,
        _ => Kind::Shell,
    }
}

/// A pane: the last screen received, plus the window's own state for it.
pub struct Pane {
    pub snapshot: Snapshot,
    pub kind: Kind,
    /// Set when the program ended: the pane stays, showing its last screen, until dismissed.
    pub exit: Option<Option<i32>>,
    /// Lines scrolled back into the history; 0 is the live screen.
    pub offset: u32,
    pub selection: Option<Selection>,
    /// The name shown in the session list and the pane header, such as "Claude Code 2".
    pub name: String,
}

impl Pane {
    /// A new pane for a snapshot; `kind` comes from the session's command.
    pub fn new(snapshot: Snapshot, kind: Kind) -> Self {
        Self {
            snapshot,
            kind,
            exit: None,
            offset: 0,
            selection: None,
            name: kind.label().to_string(),
        }
    }

    /// The text to draw for one row. The text shaper applies the bidi algorithm, so a visual-order
    /// row (Claude Code) is first put back into reading order; the shaper then draws it the way
    /// Claude did. Rows from other programs are already in reading order.
    pub fn display_line(&self, line: &str) -> String {
        display_line(line, self.kind.prints_visual_order())
    }

    /// The rows as the user reads them, for copying: always reading order.
    pub fn reading_lines(&self) -> Vec<String> {
        self.snapshot
            .lines
            .iter()
            .map(|l| self.display_line(l))
            .collect()
    }

    /// Whether the program has ended.
    pub fn ended(&self) -> bool {
        self.exit.is_some()
    }
}

/// See [`Pane::display_line`].
pub fn display_line(line: &str, visual_order: bool) -> String {
    if visual_order {
        dawsha_terminal::bidi::logical_from_visual(line)
    } else {
        line.to_string()
    }
}

/// Names panes "Shell", "Shell 2", "Claude Code"... in session order, so names stay the same
/// after a window reconnects.
pub fn name_panes(panes: &mut [Pane]) {
    let mut order: Vec<usize> = (0..panes.len()).collect();
    order.sort_by_key(|&i| panes[i].snapshot.session);
    let mut counts = std::collections::HashMap::new();
    for i in order {
        let n = counts.entry(panes[i].kind.label()).or_insert(0u32);
        *n += 1;
        panes[i].name = if *n == 1 {
            panes[i].kind.label().to_string()
        } else {
            format!("{} {}", panes[i].kind.label(), n)
        };
    }
}
