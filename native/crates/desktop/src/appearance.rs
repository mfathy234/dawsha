//! Settings > Appearance's two style choices, saved under `appearance` as Electron saves them.

use serde_json::{json, Map, Value};

/// How a pane is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaneStyle {
    #[default]
    Classic,
    Quiet,
}

/// Where the views and New session live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameStyle {
    #[default]
    TopBar,
    Sidebar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Appearance {
    pub panes: PaneStyle,
    pub frame: FrameStyle,
}

impl Appearance {
    /// What the Desktop app style turns on.
    pub const DESKTOP: Appearance = Appearance {
        panes: PaneStyle::Quiet,
        frame: FrameStyle::Sidebar,
    };

    pub fn quiet(self) -> bool {
        self.panes == PaneStyle::Quiet
    }

    pub fn framed(self) -> bool {
        self.frame == FrameStyle::Sidebar
    }
}

pub(crate) fn parse(obj: &Map<String, Value>) -> Appearance {
    let word = |key: &str| {
        obj.get("appearance")
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
    };
    Appearance {
        panes: match word("panes") {
            Some("quiet") => PaneStyle::Quiet,
            _ => PaneStyle::Classic,
        },
        frame: match word("frame") {
            Some("sidebar") => FrameStyle::Sidebar,
            _ => FrameStyle::TopBar,
        },
    }
}

/// The whole `appearance` object; the tone is kept here too, so saving one never drops another.
pub(crate) fn write(appearance: Appearance, warm: bool, obj: &mut Map<String, Value>) {
    let panes = if appearance.quiet() {
        "quiet"
    } else {
        "classic"
    };
    let frame = if appearance.framed() {
        "sidebar"
    } else {
        "topbar"
    };
    let tone = if warm { "warm" } else { "cool" };
    obj.insert(
        "appearance".into(),
        json!({ "panes": panes, "frame": frame, "tone": tone }),
    );
}
