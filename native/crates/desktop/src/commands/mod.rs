//! Every command of the window, built from its state: what the palette lists, what a key press
//! runs and what the shortcut lists show.

mod actions;
mod dynamic;
mod table;

use crate::app::{App, Layout, Msg};
use crate::palette::PaletteItem;
use crate::pane::Kind;
use crate::shortcuts::{
    self, bind, effective_keys, format_shortcut, matches_binding, parse_shortcut, KeyBinding,
    KeyPress,
};
use iced::Task;
pub use table::{Def, DEFS};

/// One command, as it stands now.
#[derive(Debug, Clone)]
pub struct Command {
    /// Dawsha 1's id.
    pub id: String,
    /// The words on its row.
    pub title: String,
    /// The group it is listed under.
    pub group: &'static str,
    /// Extra words that find it.
    pub keywords: Option<String>,
    /// The grey text on its right.
    pub hint: Option<String>,
    /// The agent whose mark leads the row.
    pub mark: Option<Kind>,
    /// Listed only once something is typed.
    pub search_only: bool,
    /// The keys it answers to now.
    pub keys: Vec<KeyBinding>,
    /// Its keys count only in the Sessions layouts.
    pub scope_grid: bool,
    /// What running it sends, in order.
    pub run: Vec<Msg>,
}

impl Command {
    /// The first of its keys, as text.
    pub fn shortcut(&self) -> Option<String> {
        self.keys
            .first()
            .map(|key| shortcuts::shown(&format_shortcut(key)))
    }
}

impl PaletteItem for Command {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn group(&self) -> &str {
        self.group
    }
    fn keywords(&self) -> Option<&str> {
        self.keywords.as_deref()
    }
    fn search_only(&self) -> bool {
        self.search_only
    }
}

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    crate::app::sessions::is_sessions(layout)
}

/// The keys a command has before the user changes them.
pub fn default_keys(def: &Def) -> Vec<KeyBinding> {
    def.keys.iter().map(|text| bind(text)).collect()
}

/// The keys a command of the table answers to with the user's own applied.
pub fn keys_of(app: &App, def: &Def) -> Vec<KeyBinding> {
    let saved = app.settings.keybindings.get(def.id).map(String::as_str);
    effective_keys(&default_keys(def), saved)
}

/// The text of the key a command answers to, for menus and hints.
pub fn shortcut_for(app: &App, id: &str) -> Option<String> {
    let def = DEFS.iter().find(|def| def.id == id)?;
    keys_of(app, def)
        .first()
        .map(|key| shortcuts::shown(&format_shortcut(key)))
}

/// The palette's keys: the chosen one, then Ctrl+Shift+P.
pub fn palette_bindings(app: &App) -> [KeyBinding; 2] {
    let chosen = parse_shortcut(&app.settings.palette_shortcut)
        .unwrap_or_else(|| bind(shortcuts::DEFAULT_PALETTE_SHORTCUT));
    [chosen, bind("Ctrl+Shift+P")]
}

/// The palette's key as text.
pub fn palette_label(app: &App) -> String {
    shortcuts::shown(&format_shortcut(&palette_bindings(app)[0]))
}

/// Whether `press` opens or closes the palette.
pub fn is_palette_press(app: &App, press: &KeyPress) -> bool {
    palette_bindings(app)
        .iter()
        .any(|binding| matches_binding(press, binding))
}

fn command(app: &App, def: &Def) -> Command {
    Command {
        id: def.id.to_string(),
        title: def.title.to_string(),
        group: "Actions",
        keywords: (!def.keywords.is_empty()).then(|| def.keywords.to_string()),
        hint: None,
        mark: None,
        search_only: def.search_only,
        keys: keys_of(app, def),
        scope_grid: def.scope_grid,
        run: actions::messages(app, def.id),
    }
}

/// Every command that can run now, in Dawsha 1's order.
pub fn list(app: &App) -> Vec<Command> {
    DEFS.iter()
        .filter(|def| actions::enabled(app, def.id))
        .map(|def| command(app, def))
        .chain(dynamic::commands(app))
        .collect()
}

/// The command `press` runs now, if any. Only the table's commands have keys, so a key press
/// costs one pass over it.
pub fn for_press(app: &App, press: &KeyPress) -> Option<Command> {
    DEFS.iter()
        .filter(|def| !def.scope_grid || is_sessions(app.layout))
        .find(|def| {
            keys_of(app, def)
                .iter()
                .any(|binding| matches_binding(press, binding))
                && actions::enabled(app, def.id)
        })
        .map(|def| command(app, def))
}

/// Commands after which the Settings page stays open.
fn keeps_settings(id: &str) -> bool {
    const KEEP: [&str; 9] = [
        "view.settings",
        "app.theme",
        "app.updates",
        "app.shortcuts",
        "settings.export",
        "settings.import",
        "view.mini",
        "clipboard.open",
        "notifications.open",
    ];
    KEEP.contains(&id) || id.starts_with("account:")
}

/// Runs a command.
pub fn run(app: &mut App, command: Command) -> Task<Msg> {
    let mut messages = command.run;
    if app.show_settings && !keeps_settings(&command.id) {
        messages.insert(0, Msg::ToggleSettings);
    }
    let tasks: Vec<_> = messages
        .into_iter()
        .map(|message| crate::app::update(app, message))
        .collect();
    Task::batch(tasks)
}
