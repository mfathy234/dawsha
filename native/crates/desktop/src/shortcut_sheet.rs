//! The read-only list of shortcuts: grouped by area, numbered rows collapsed, and searched.

/// The groups, in order.
pub const SHEET_GROUPS: [&str; 9] = [
    "General",
    "Chat",
    "Sessions",
    "Panes",
    "Terminal",
    "Files",
    "Run and debug",
    "Tools and HTTP",
    "Views",
];

/// A row of the sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetEntry {
    /// What the key does.
    pub title: String,
    /// The key.
    pub keys: String,
    /// Extra words the search matches.
    pub terms: String,
}

/// A group and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetGroup {
    /// The group's name.
    pub label: &'static str,
    /// Its rows.
    pub entries: Vec<SheetEntry>,
}

/// A command as the sheet sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetCommand {
    /// The command's id.
    pub id: String,
    /// The command's title.
    pub title: String,
    /// Its key, if it has one.
    pub shortcut: Option<String>,
}

/// The group a command id belongs to.
pub fn sheet_group_for(id: &str) -> &'static str {
    let starts = |prefix| id.starts_with(prefix);
    if starts("session.") || starts("layout.") || starts("replay.") {
        "Sessions"
    } else if starts("terminal.") || id == "pane.find" {
        "Terminal"
    } else if starts("pane.") || starts("tab.") || starts("git.") {
        "Panes"
    } else if starts("files.") || id == "view.files" || id == "view.quickopen" {
        "Files"
    } else if starts("debug.") {
        "Run and debug"
    } else if starts("tools.") || starts("http.") {
        "Tools and HTTP"
    } else if starts("view.") || starts("app.") {
        "Views"
    } else {
        "General"
    }
}

/// Keys that work without being a command.
pub fn fixed_entries(palette_keys: &str) -> Vec<(&'static str, SheetEntry)> {
    [
        ("General", "Open the command palette", palette_keys),
        (
            "Chat",
            "Park this message or bring back the last one",
            "Ctrl+S",
        ),
        (
            "Terminal",
            "Interrupt the agent (Esc stays in the terminal)",
            "Esc",
        ),
        ("Files", "Save the open file", "Ctrl+S"),
        (
            "Terminal",
            "Tab and Shift+Tab go to the agent (Claude Code mode switch, shell completion)",
            "Tab",
        ),
    ]
    .into_iter()
    .map(|(group, title, keys)| {
        let entry = SheetEntry {
            title: title.into(),
            keys: crate::shortcuts::shown(keys),
            terms: String::new(),
        };
        (group, entry)
    })
    .collect()
}

/// "Focus pane 3" gives ("Focus pane", '3').
fn numbered(title: &str) -> Option<(&str, u32)> {
    let digit = title.chars().last()?.to_digit(10).filter(|d| *d > 0)?;
    let head = title[..title.len() - 1].strip_suffix(' ')?;
    Some((head, digit))
}

/// "Focus pane 1" … "Focus pane 9" on Ctrl+1 … Ctrl+9 become one row.
fn collapse(entries: Vec<SheetEntry>) -> Vec<SheetEntry> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < entries.len() {
        let first = &entries[at];
        let mut run = 1;
        if let Some((head, digit)) = numbered(&first.title) {
            if let Some(base) = first.keys.strip_suffix(&digit.to_string()) {
                while entries.get(at + run).is_some_and(|next| {
                    let number = digit + u32::try_from(run).unwrap_or(u32::MAX);
                    next.title == format!("{head} {number}")
                        && next.keys == format!("{base}{number}")
                }) {
                    run += 1;
                }
            }
            if run >= 3 {
                let last = &entries[at + run - 1];
                let end = |text: &str| text.chars().last().map(String::from).unwrap_or_default();
                out.push(SheetEntry {
                    title: format!("{head} {digit}–{}", end(&last.title)),
                    keys: format!("{}…{}", first.keys, end(&last.keys)),
                    terms: entries[at..at + run]
                        .iter()
                        .map(|e| format!("{} {}", e.title, e.keys))
                        .collect::<Vec<_>>()
                        .join(" "),
                });
                at += run;
                continue;
            }
        }
        out.push(first.clone());
        at += 1;
    }
    out
}

/// Every command that has a key, once, then the fixed keys, by group.
pub fn build_sheet(
    commands: &[SheetCommand],
    fixed: &[(&'static str, SheetEntry)],
) -> Vec<SheetGroup> {
    let mut groups: Vec<SheetGroup> = SHEET_GROUPS
        .iter()
        .map(|&label| SheetGroup {
            label,
            entries: Vec::new(),
        })
        .collect();
    let listed = commands.iter().filter_map(|command| {
        command.shortcut.as_ref().map(|keys| {
            let entry = SheetEntry {
                title: command.title.clone(),
                keys: keys.clone(),
                terms: String::new(),
            };
            (sheet_group_for(&command.id), entry)
        })
    });
    for (label, entry) in listed.chain(fixed.iter().cloned()) {
        if let Some(group) = groups.iter_mut().find(|g| g.label == label) {
            if !group
                .entries
                .iter()
                .any(|e| e.keys == entry.keys && e.title == entry.title)
            {
                group.entries.push(entry);
            }
        }
    }
    groups
        .into_iter()
        .filter(|group| !group.entries.is_empty())
        .map(|group| SheetGroup {
            label: group.label,
            entries: collapse(group.entries),
        })
        .collect()
}

/// The rows holding every word of `query` in their group, title, keys or extra words.
pub fn filter_sheet(groups: &[SheetGroup], query: &str) -> Vec<SheetGroup> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    groups
        .iter()
        .map(|group| SheetGroup {
            label: group.label,
            entries: group
                .entries
                .iter()
                .filter(|entry| {
                    let text = format!(
                        "{} {} {} {}",
                        group.label, entry.title, entry.keys, entry.terms
                    )
                    .to_lowercase();
                    words.iter().all(|word| text.contains(word))
                })
                .cloned()
                .collect(),
        })
        .filter(|group| !group.entries.is_empty())
        .collect()
}
