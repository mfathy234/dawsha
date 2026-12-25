//! The saved switches of the Orchestrator. On by default; nothing starts without the person's Start either way.

use serde_json::{json, Value};

/// The most tool names the switched-off list holds.
const OFF_MAX: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrchestratorSettings {
    pub enabled: bool,
    /// The tools of the `dawsha-orchestrator` server the person turned off.
    pub off_tools: Vec<String>,
}

impl Default for OrchestratorSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            off_tools: Vec::new(),
        }
    }
}

impl OrchestratorSettings {
    pub fn tool_on(&self, name: &str) -> bool {
        self.off_tools.iter().all(|off| off != name)
    }

    pub fn with_tool(&self, name: &str, on: bool) -> Self {
        let others = self.off_tools.iter().filter(|off| *off != name).cloned();
        let off = (!on).then(|| name.to_string());
        Self {
            off_tools: others.chain(off).take(OFF_MAX).collect(),
            ..self.clone()
        }
    }

    /// A damaged entry reads as off.
    pub fn from_json(value: &Value) -> Self {
        Self {
            enabled: value["enabled"].as_bool() == Some(true),
            off_tools: value["offTools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().map(str::to_string))
                .take(OFF_MAX)
                .collect(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "enabled": self.enabled, "offTools": self.off_tools })
    }
}
