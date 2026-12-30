//! What the Sessions page remembers, saved under Dawsha 1's keys: the layout, how the grid is
//! arranged, dimming and the Side panel.

use crate::app::Layout;
use crate::panel::ChatCard;
use serde_json::{json, Map, Value};

/// The Side panel's narrowest, widest and first width.
pub const PANEL_MIN: f32 = 280.0;
/// The widest.
pub const PANEL_MAX: f32 = 640.0;
/// The first width.
pub const PANEL_DEFAULT: f32 = 380.0;
/// The session beside the Side panel never gets narrower than this.
pub const SESSION_MIN: f32 = 480.0;

/// The database pane's narrowest, widest and first width.
pub const DB_PANE_MIN: f32 = 420.0;
/// The widest.
pub const DB_PANE_MAX: f32 = 900.0;
/// The first width.
pub const DB_PANE_DEFAULT: f32 = 640.0;

/// The database pane beside the terminals, as it was left.
#[derive(Debug, Clone, PartialEq)]
pub struct DbPanePrefs {
    /// Whether it is open.
    pub open: bool,
    /// Its width.
    pub width: f32,
    /// Whether it stands left of the terminals.
    pub left: bool,
    /// The id of the connection last used.
    pub connection: String,
}

impl Default for DbPanePrefs {
    fn default() -> Self {
        Self {
            open: false,
            width: DB_PANE_DEFAULT,
            left: false,
            connection: String::new(),
        }
    }
}

/// How the Grid layout arranges its sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridStyle {
    /// Calm focus: one large session, the rest beside it.
    #[default]
    Focus,
    /// Mission control: every session the same size.
    Tiles,
}

impl GridStyle {
    /// The words the menus use.
    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Calm focus",
            Self::Tiles => "Mission control",
        }
    }
}

/// The tabs of the Side panel that have something to show in this app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideTab {
    /// The files changed in its folder.
    Changes,
    /// Its to-do list.
    Plan,
    /// The checks of its last reply.
    Checks,
    /// The notes and tasks of the session, its project and everywhere.
    Notes,
    /// What it planned, used and started.
    #[default]
    InChat,
    /// The HTTP calls it made.
    Http,
    /// The Orchestrator's work, only for its own sessions; never saved as the open tab of others.
    Work,
}

impl SideTab {
    /// Every tab, in the order shown.
    pub const ALL: [Self; 6] = [
        Self::Changes,
        Self::Plan,
        Self::Notes,
        Self::InChat,
        Self::Checks,
        Self::Http,
    ];

    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Plan => "plan",
            Self::Checks => "checks",
            Self::InChat => "inventory",
            Self::Notes => "notes",
            Self::Http => "http",
            Self::Work => "work",
        }
    }

    /// The tab a saved word names; Work is never saved.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.id() == id)
    }

    /// The one word under the tab's icon.
    pub fn short(self) -> &'static str {
        match self {
            Self::InChat => "Chat",
            other => other.label(),
        }
    }

    /// The shown word.
    pub fn label(self) -> &'static str {
        match self {
            Self::Changes => "Changes",
            Self::Plan => "Plan",
            Self::Checks => "Checks",
            Self::InChat => "In this chat",
            Self::Notes => "Notes",
            Self::Http => "HTTP",
            Self::Work => "Work",
        }
    }
}

/// The Sessions page's saved choices.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionsPrefs {
    /// Grid, Board or Panel; an older save may name Focus or Chat.
    pub layout: Layout,
    /// How the Grid layout arranges its sessions.
    pub grid_style: GridStyle,
    /// Whether the session picked in Calm focus moves to the large spot.
    pub focus_moves_selected: bool,
    /// Whether sessions other than the focused one are dimmed.
    pub dim_others: bool,
    /// Whether the Side panel is open rather than folded to its rail.
    pub panel_open: bool,
    /// The Side panel's width.
    pub panel_width: f32,
    /// Its open tab.
    pub panel_tab: SideTab,
    /// The order of the In this chat cards, every card once.
    pub chat_order: Vec<ChatCard>,
    /// The In this chat cards folded to their title.
    pub chat_folded: Vec<ChatCard>,
    /// The database pane beside the terminals.
    pub db_pane: DbPanePrefs,
}

impl Default for SessionsPrefs {
    fn default() -> Self {
        Self {
            layout: Layout::Grid,
            grid_style: GridStyle::Focus,
            focus_moves_selected: false,
            dim_others: false,
            panel_open: true,
            panel_width: PANEL_DEFAULT,
            panel_tab: SideTab::InChat,
            chat_order: ChatCard::ALL.to_vec(),
            chat_folded: Vec::new(),
            db_pane: DbPanePrefs::default(),
        }
    }
}

fn layout_id(layout: Layout) -> &'static str {
    match layout {
        Layout::Board => "board",
        Layout::Panel => "panel",
        _ => "grid",
    }
}

/// Reads the choices from a settings object; anything missing or unknown keeps its default.
pub fn read(object: &Map<String, Value>) -> SessionsPrefs {
    let text = |key: &str| object.get(key).and_then(Value::as_str);
    let flag = |key: &str| object.get(key).and_then(Value::as_bool);
    let panel = object.get("sidePanel").and_then(Value::as_object);
    let start = SessionsPrefs::default();
    SessionsPrefs {
        layout: match text("sessionsLayout") {
            Some("board") => Layout::Board,
            Some("panel") => Layout::Panel,
            Some("focus") => Layout::Focus,
            Some("chat") => Layout::Chat,
            _ => Layout::Grid,
        },
        grid_style: match text("gridStyle") {
            Some("tiles") => GridStyle::Tiles,
            _ => GridStyle::Focus,
        },
        focus_moves_selected: flag("focusMovesSelected").unwrap_or(false),
        dim_others: flag("dimOtherPanes").unwrap_or(false),
        panel_open: panel
            .and_then(|p| p.get("open"))
            .and_then(Value::as_bool)
            .unwrap_or(start.panel_open),
        panel_width: panel
            .and_then(|p| p.get("width"))
            .and_then(Value::as_f64)
            .filter(|width| width.is_finite())
            .map_or(start.panel_width, |width| {
                (width.round() as f32).clamp(PANEL_MIN, PANEL_MAX)
            }),
        panel_tab: panel
            .and_then(|p| p.get("tab"))
            .and_then(Value::as_str)
            .and_then(SideTab::from_id)
            .unwrap_or_default(),
        chat_order: order(panel.and_then(|p| p.get("inventoryOrder"))),
        chat_folded: folded(panel.and_then(|p| p.get("inventoryFolded"))),
        db_pane: db_pane(object.get("databasePane").and_then(Value::as_object)),
    }
}

/// The saved database pane; anything missing or out of range keeps its default.
fn db_pane(saved: Option<&Map<String, Value>>) -> DbPanePrefs {
    let start = DbPanePrefs::default();
    let Some(saved) = saved else {
        return start;
    };
    DbPanePrefs {
        open: saved.get("open").and_then(Value::as_bool).unwrap_or(false),
        width: saved
            .get("width")
            .and_then(Value::as_f64)
            .filter(|width| width.is_finite())
            .map_or(start.width, |width| {
                (width.round() as f32).clamp(DB_PANE_MIN, DB_PANE_MAX)
            }),
        left: saved.get("side").and_then(Value::as_str) == Some("left"),
        connection: saved
            .get("connection")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    }
}

/// A saved card order kept whole: unknown and repeated words are dropped, missing cards are added.
fn order(saved: Option<&Value>) -> Vec<ChatCard> {
    let mut cards: Vec<ChatCard> = Vec::new();
    for word in saved.and_then(Value::as_array).into_iter().flatten() {
        let found = ChatCard::ALL
            .into_iter()
            .find(|card| word.as_str() == Some(card.id()));
        cards.extend(found.filter(|card| !cards.contains(card)));
    }
    if cards == ChatCard::IN_2_0_4 {
        return ChatCard::ALL.to_vec();
    }
    for (at, card) in ChatCard::ALL.into_iter().enumerate() {
        if !cards.contains(&card) {
            cards.insert(at.min(cards.len()), card);
        }
    }
    cards
}

fn folded(saved: Option<&Value>) -> Vec<ChatCard> {
    let words = saved.and_then(Value::as_array).into_iter().flatten();
    let words: Vec<&str> = words.filter_map(Value::as_str).collect();
    ChatCard::ALL
        .into_iter()
        .filter(|card| words.contains(&card.id()))
        .collect()
}

/// Writes the choices into a settings object.
pub fn write(prefs: &SessionsPrefs, object: &mut Map<String, Value>) {
    let mut put = |key: &str, value: Value| {
        object.insert(key.to_string(), value);
    };
    put("sessionsLayout", json!(layout_id(prefs.layout)));
    put(
        "gridStyle",
        json!(match prefs.grid_style {
            GridStyle::Focus => "focus",
            GridStyle::Tiles => "tiles",
        }),
    );
    put("focusMovesSelected", json!(prefs.focus_moves_selected));
    put("dimOtherPanes", json!(prefs.dim_others));
    put(
        "sidePanel",
        json!({
            "open": prefs.panel_open,
            "width": prefs.panel_width,
            "tab": prefs.panel_tab.id(),
            "inventoryOrder": prefs.chat_order.iter().map(|card| card.id()).collect::<Vec<_>>(),
            "inventoryFolded": prefs.chat_folded.iter().map(|card| card.id()).collect::<Vec<_>>(),
        }),
    );
    put(
        "databasePane",
        json!({
            "open": prefs.db_pane.open,
            "width": prefs.db_pane.width,
            "side": if prefs.db_pane.left { "left" } else { "right" },
            "connection": prefs.db_pane.connection,
        }),
    );
}
