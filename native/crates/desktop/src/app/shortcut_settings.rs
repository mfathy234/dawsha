//! The Shortcuts section of Settings: the rows, recording a key, conflicts and restoring defaults.

use super::palette::CommandMsg;
use super::App;
use crate::commands::{default_keys, keys_of, DEFS};
use crate::shortcut_sheet::{sheet_group_for, SHEET_GROUPS};
use crate::shortcuts::{
    bind, find_conflicts, format_shortcut, override_for, parse_shortcut, record_combo,
    reserved_keys, shown, BindingOwner, Conflict, KeyBinding, KeyPress, Recorded,
    DEFAULT_PALETTE_SHORTCUT,
};

/// The palette's own row.
pub const PALETTE_ID: &str = "app.palette-shortcut";
/// The shortcut that takes a picture of a window, which works in every program.
pub const SNAP_ID: &str = "app.snap-window";
const PALETTE_TITLE: &str = "Open the command palette";

/// A recorded key that something else already has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// The command being changed.
    pub id: String,
    /// The recorded key.
    pub binding: KeyBinding,
    /// What has it.
    pub conflicts: Vec<Conflict>,
}

/// What the section holds.
#[derive(Debug, Default)]
pub struct SettingsKeys {
    /// The search text.
    pub query: String,
    /// The command whose key is being recorded.
    pub recording: Option<String>,
    /// The conflict waiting for a choice.
    pub pending: Option<Pending>,
    /// Why the last press was refused, with its command.
    pub notice: Option<(String, &'static str)>,
    /// Whether "restore every default" is being asked.
    pub restore_ask: bool,
}

/// One command's row.
#[derive(Debug, Clone)]
pub struct Row {
    /// The command's id.
    pub id: String,
    /// The command's title.
    pub title: String,
    /// Its area.
    pub group: &'static str,
    /// The key it answers to.
    pub keys: Vec<KeyBinding>,
    /// The keys it has by default.
    pub defaults: Vec<KeyBinding>,
    /// Whether the user changed it.
    pub overridden: bool,
}

impl Row {
    fn owner(&self) -> BindingOwner {
        let scope_grid = DEFS.iter().any(|d| d.id == self.id && d.scope_grid);
        BindingOwner {
            id: self.id.clone(),
            title: self.title.clone(),
            keys: self.keys.clone(),
            scope_grid,
            key_when: false,
        }
    }
}

/// A row for the palette and each command of the table, grouped, keyed ones first, by name.
pub fn rows(app: &App) -> Vec<Row> {
    let palette = &app.settings.palette_shortcut;
    let mut rows = vec![Row {
        id: PALETTE_ID.into(),
        title: PALETTE_TITLE.into(),
        group: "General",
        keys: parse_shortcut(palette).into_iter().collect(),
        defaults: vec![bind(DEFAULT_PALETTE_SHORTCUT)],
        overridden: palette != DEFAULT_PALETTE_SHORTCUT,
    }];
    rows.extend(DEFS.iter().map(|def| Row {
        id: def.id.into(),
        title: def.title.into(),
        group: sheet_group_for(def.id),
        keys: keys_of(app, def),
        defaults: default_keys(def),
        overridden: app.settings.keybindings.contains_key(def.id),
    }));
    rows.sort_by_cached_key(|row| {
        (
            SHEET_GROUPS.iter().position(|g| *g == row.group),
            row.keys.is_empty(),
            row.title.to_lowercase(),
        )
    });
    rows
}

/// The rows the search finds: every word in the group, the title or the key.
pub fn visible_rows(app: &App) -> Vec<Row> {
    let words: Vec<String> = app
        .keyboard
        .settings
        .query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let mut rows = rows(app);
    rows.retain(|row| {
        let keys: Vec<String> = row
            .keys
            .iter()
            .map(|key| shown(&format_shortcut(key)))
            .collect();
        let text = format!("{} {} {}", row.group, row.title, keys.join(" ")).to_lowercase();
        words.iter().all(|word| text.contains(word))
    });
    rows
}

/// How many shortcuts differ from the defaults.
pub fn changed(app: &App) -> usize {
    app.settings.keybindings.len()
        + usize::from(app.settings.palette_shortcut != DEFAULT_PALETTE_SHORTCUT)
}

fn clear(app: &mut App, id: &str) {
    let id = id.to_string();
    super::change_settings(app, |s| {
        s.keybindings.insert(id, String::new());
    });
}

fn apply(app: &mut App, row: &Row, binding: &KeyBinding) {
    if row.id == PALETTE_ID {
        let text = format_shortcut(binding);
        super::change_settings(app, |s| s.palette_shortcut = text);
        return;
    }
    let saved = override_for(&row.defaults, binding);
    let id = row.id.clone();
    super::change_settings(app, |s| match saved {
        Some(text) => {
            s.keybindings.insert(id, text);
        }
        None => {
            s.keybindings.remove(&id);
        }
    });
}

fn assign(app: &mut App, id: &str, binding: KeyBinding) {
    let rows = rows(app);
    let Some(row) = rows.iter().find(|row| row.id == id) else {
        return;
    };
    let reserved: Vec<_> = reserved_keys(&app.settings.palette_shortcut)
        .into_iter()
        .filter(|item| id != PALETTE_ID || item.title != PALETTE_TITLE)
        .collect();
    let others: Vec<_> = rows
        .iter()
        .filter(|other| other.id != PALETTE_ID)
        .map(Row::owner)
        .collect();
    let conflicts = find_conflicts(&binding, &row.owner(), &others, &reserved);
    if conflicts.is_empty() {
        apply(app, row, &binding);
    } else {
        app.keyboard.settings.pending = Some(Pending {
            id: id.to_string(),
            binding,
            conflicts,
        });
    }
}

/// One key press while recording. Backspace or Delete removes the key.
pub(super) fn record(app: &mut App, press: &KeyPress) {
    let Some(id) = app.keyboard.settings.recording.clone() else {
        return;
    };
    let bare = !press.ctrl && !press.alt && !press.meta && !press.shift;
    if bare && (press.key == "Backspace" || press.key == "Delete") {
        app.keyboard.settings.recording = None;
        if id == PALETTE_ID {
            app.keyboard.settings.notice = Some((id, "The command palette needs a shortcut."));
        } else if id == SNAP_ID {
            app.keyboard.settings.notice = Some((id, "Turn the switch off to have no shortcut."));
        } else {
            clear(app, &id);
        }
        return;
    }
    match record_combo(press) {
        Recorded::Waiting => {}
        Recorded::Cancel => app.keyboard.settings.recording = None,
        Recorded::Invalid(reason) => app.keyboard.settings.notice = Some((id, reason)),
        Recorded::Binding(binding) if id == SNAP_ID => record_snap(app, &binding),
        Recorded::Binding(binding) => {
            app.keyboard.settings.recording = None;
            app.keyboard.settings.notice = None;
            assign(app, &id, binding);
        }
    }
}

/// Keeps recording when the shortcut cannot work in every program, and says why.
fn record_snap(app: &mut App, binding: &KeyBinding) {
    let label = format_shortcut(binding);
    let taken = rows(app).iter().any(|row| row.keys.contains(binding));
    let refused = if taken {
        Some("Dawsha uses this shortcut already.")
    } else {
        crate::snap::parse_shortcut(&label).err()
    };
    app.keyboard.settings.notice = refused.map(|why| (SNAP_ID.to_string(), why));
    if refused.is_none() {
        app.keyboard.settings.recording = None;
        super::change_settings(app, |s| s.snap_window_key = label);
    }
}

fn replace(app: &mut App) {
    let Some(pending) = app.keyboard.settings.pending.take() else {
        return;
    };
    if pending
        .conflicts
        .iter()
        .any(|c| matches!(c, Conflict::Reserved { .. }))
    {
        return;
    }
    for conflict in &pending.conflicts {
        if let Conflict::Command { id, .. } = conflict {
            clear(app, id);
        }
    }
    if let Some(row) = rows(app).into_iter().find(|row| row.id == pending.id) {
        apply(app, &row, &pending.binding);
    }
}

/// Applies one message of the section.
pub(super) fn update(app: &mut App, message: CommandMsg) {
    let state = &mut app.keyboard.settings;
    match message {
        CommandMsg::Search(query) => state.query = query,
        CommandMsg::Record(id) => {
            let stop = state.recording.as_deref() == Some(id.as_str());
            state.recording = (!stop).then_some(id);
            state.pending = None;
            state.notice = None;
        }
        CommandMsg::Reset(id) => {
            state.pending = None;
            state.notice = None;
            super::change_settings(app, |s| {
                if id == PALETTE_ID {
                    s.palette_shortcut = DEFAULT_PALETTE_SHORTCUT.into();
                } else {
                    s.keybindings.remove(&id);
                }
            });
        }
        CommandMsg::Replace => replace(app),
        CommandMsg::KeepOld => state.pending = None,
        CommandMsg::AskRestore => {
            state.recording = None;
            app.keyboard.settings.restore_ask = changed(app) > 0;
        }
        CommandMsg::ConfirmRestore => {
            if std::mem::take(&mut state.restore_ask) {
                state.pending = None;
                state.notice = None;
                super::change_settings(app, |s| {
                    s.keybindings.clear();
                    s.palette_shortcut = DEFAULT_PALETTE_SHORTCUT.into();
                });
            }
        }
        CommandMsg::CancelRestore => state.restore_ask = false,
        _ => {}
    }
}
