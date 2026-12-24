//! The smaller Settings rows, under the names Dawsha 1 saves them with: the recap line, live activity, rows in "In this
//! chat", how new sessions open, the shell drawer, the programs a person may point at and the recording limits.

use crate::pane::Kind;
use dawsha_core::local_path::is_local;
use serde_json::{json, Map, Value};
use std::path::Path;

pub const DRAWER_MIN: u16 = 120;
pub const DRAWER_MAX: u16 = 600;
const DRAWER_DEFAULT: u16 = 240;
const AGY_PATH_MAX: usize = 1000;
const JAR_PATH_MAX: usize = 4096;

/// Which agents open as Chat; shells always open as terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatViews {
    pub claude: bool,
    pub codex: bool,
    pub agy: bool,
}

impl ChatViews {
    pub fn chat(self, kind: Kind) -> bool {
        match kind {
            Kind::Claude => self.claude,
            Kind::Codex => self.codex,
            Kind::Antigravity => self.agy,
            Kind::Shell => false,
        }
    }

    pub fn set(&mut self, kind: Kind, chat: bool) {
        match kind {
            Kind::Claude => self.claude = chat,
            Kind::Codex => self.codex = chat,
            Kind::Antigravity => self.agy = chat,
            Kind::Shell => {}
        }
    }
}

/// Whether the app moves things less: as Windows asks, or whatever the person chose here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReduceMotion {
    #[default]
    Windows,
    On,
    Off,
}

impl ReduceMotion {
    /// The one answer everything reads; `system` is what Windows asks for.
    pub fn effective(self, system: bool) -> bool {
        match self {
            ReduceMotion::Windows => system,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        }
    }

    fn parse(word: Option<&str>) -> Self {
        match word {
            Some("on") => ReduceMotion::On,
            Some("off") => ReduceMotion::Off,
            _ => ReduceMotion::Windows,
        }
    }

    fn word(self) -> &'static str {
        match self {
            ReduceMotion::Windows => "windows",
            ReduceMotion::On => "on",
            ReduceMotion::Off => "off",
        }
    }
}

/// The recording limits the person chose. An unset one deletes nothing.
pub use dawsha_recordings::limits::Limits;

/// The saved path to agy, for the workers that start it away from the window.
static AGY: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// Keeps the saved path where those workers read it.
pub fn share_agy_path(path: &str) {
    if let Ok(mut held) = AGY.write() {
        path.clone_into(&mut held);
    }
}

/// What names agy when it is somewhere unusual: the environment first, then the saved path.
pub fn agy_override() -> Option<String> {
    std::env::var(crate::limits_worker::AGY_COMMAND_VAR)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            let saved = AGY.read().ok()?.clone();
            (!saved.is_empty()).then_some(saved)
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct More {
    pub show_recap: bool,
    /// Whether "New chat…" is offered in the New session menu.
    pub relay_in_menu: bool,
    /// Whether a session stopped by a usage limit is told to continue once it resets.
    pub carry_on_after_limit: bool,
    /// Whether the PC is kept from sleeping while agents work on mains power.
    pub keep_awake: bool,
    /// Whether the setup guide was closed once.
    pub onboarding_dismissed: bool,
    pub live_activity_motion: bool,
    pub reduce_motion: ReduceMotion,
    pub compact_inventory: bool,
    pub chat_views: ChatViews,
    pub shell_drawer_height: u16,
    /// Where the person says `agy` is; empty looks in the usual places.
    pub agy_path: String,
    /// The PlantUML jar to draw with; empty uses the one already downloaded.
    pub plantuml_jar_path: String,
    /// Where LM Studio listens on this PC; empty is its usual address.
    pub lm_studio_address: String,
    /// Where Ollama listens on this PC; empty is its usual address.
    pub ollama_address: String,
    pub recording_limits: Limits,
}

impl Default for More {
    fn default() -> Self {
        Self {
            show_recap: true,
            relay_in_menu: true,
            carry_on_after_limit: true,
            keep_awake: true,
            onboarding_dismissed: false,
            live_activity_motion: true,
            reduce_motion: ReduceMotion::Windows,
            compact_inventory: false,
            chat_views: ChatViews::default(),
            shell_drawer_height: DRAWER_DEFAULT,
            agy_path: String::new(),
            plantuml_jar_path: String::new(),
            lm_studio_address: String::new(),
            ollama_address: String::new(),
            recording_limits: Limits::default(),
        }
    }
}

pub fn drawer_height(value: u64) -> u16 {
    value.clamp(u64::from(DRAWER_MIN), u64::from(DRAWER_MAX)) as u16
}

/// A path typed by the person, kept only when it is on this computer. Empty clears it.
pub fn typed_path(text: &str, max: usize) -> Result<String, &'static str> {
    let path = text.trim().trim_matches('"');
    if path.is_empty() {
        return Ok(String::new());
    }
    if path.len() > max || path.chars().any(char::is_control) {
        return Err("That path is not valid.");
    }
    if !is_local(Path::new(path)) {
        return Err("Network and device paths are not used.");
    }
    Ok(path.to_string())
}

pub fn agy_path(text: &str) -> Result<String, &'static str> {
    let path = typed_path(text, AGY_PATH_MAX)?;
    // The session runs it through cmd.exe, where these would start something else.
    if path.contains(['&', '|', '<', '>', '^', '%', '"']) {
        return Err("A path with & | < > ^ % or quotes cannot be started.");
    }
    Ok(path)
}

pub fn jar_path(text: &str) -> Result<String, &'static str> {
    typed_path(text, JAR_PATH_MAX)
}

pub(crate) fn parse(obj: &Map<String, Value>) -> More {
    let not_off = |key: &str| obj.get(key).and_then(Value::as_bool) != Some(false);
    let text = |key: &str| obj.get(key).and_then(Value::as_str).unwrap_or_default();
    let address = |key: &str| dawsha_models::local_address(text(key)).unwrap_or_default();
    let view = |agent: &str| {
        obj.get("sessionViews")
            .and_then(|v| v.get(agent))
            .and_then(Value::as_str)
            == Some("chat")
    };
    More {
        show_recap: not_off("showRecap"),
        relay_in_menu: not_off("relayInMenu"),
        carry_on_after_limit: not_off("carryOnAfterLimit"),
        keep_awake: not_off("keepAwake"),
        onboarding_dismissed: obj.get("onboardingDismissed").and_then(Value::as_bool) == Some(true),
        live_activity_motion: not_off("liveActivityMotion"),
        reduce_motion: ReduceMotion::parse(obj.get("reduceMotion").and_then(Value::as_str)),
        compact_inventory: obj
            .get("sidePanel")
            .and_then(|v| v.get("inventoryDensity"))
            .and_then(Value::as_str)
            == Some("compact"),
        chat_views: ChatViews {
            claude: view("claude"),
            codex: view("codex"),
            agy: view("agy"),
        },
        shell_drawer_height: obj
            .get("shellDrawerHeight")
            .and_then(Value::as_u64)
            .map_or(DRAWER_DEFAULT, drawer_height),
        agy_path: agy_path(text("agyPath")).unwrap_or_default(),
        plantuml_jar_path: jar_path(text("plantumlJarPath")).unwrap_or_default(),
        lm_studio_address: address("lmStudioAddress"),
        ollama_address: address("ollamaAddress"),
        recording_limits: Limits::parse(obj.get(dawsha_recordings::limits::KEY)),
    }
}

/// Written after the Sessions page's `sidePanel`, so its other keys stay.
pub(crate) fn write(more: &More, obj: &mut Map<String, Value>) {
    obj.insert("showRecap".into(), more.show_recap.into());
    obj.insert("relayInMenu".into(), more.relay_in_menu.into());
    obj.insert("carryOnAfterLimit".into(), more.carry_on_after_limit.into());
    obj.insert("keepAwake".into(), more.keep_awake.into());
    obj.insert(
        "onboardingDismissed".into(),
        more.onboarding_dismissed.into(),
    );
    obj.insert(
        "liveActivityMotion".into(),
        more.live_activity_motion.into(),
    );
    obj.insert("reduceMotion".into(), more.reduce_motion.word().into());
    let density = if more.compact_inventory {
        "compact"
    } else {
        "comfortable"
    };
    let panel = obj.entry("sidePanel").or_insert_with(|| json!({}));
    if let Some(panel) = panel.as_object_mut() {
        panel.insert("inventoryDensity".into(), density.into());
    }
    let word = |chat: bool| if chat { "chat" } else { "terminal" };
    let views = more.chat_views;
    obj.insert(
        "sessionViews".into(),
        json!({ "claude": word(views.claude), "codex": word(views.codex), "agy": word(views.agy) }),
    );
    obj.insert("shellDrawerHeight".into(), more.shell_drawer_height.into());
    obj.insert("agyPath".into(), more.agy_path.clone().into());
    obj.insert(
        "plantumlJarPath".into(),
        more.plantuml_jar_path.clone().into(),
    );
    obj.insert(
        "lmStudioAddress".into(),
        more.lm_studio_address.clone().into(),
    );
    obj.insert("ollamaAddress".into(), more.ollama_address.clone().into());
    obj.insert(
        dawsha_recordings::limits::KEY.into(),
        more.recording_limits.to_value(),
    );
}
