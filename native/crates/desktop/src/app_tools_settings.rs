//! Which tools of `dawsha-app` the person left on. They read and prepare only, so they start on.

use dawsha_cli::app_mcp::TOOLS;
use serde_json::{json, Value};

const BITS: u16 = (1 << TOOLS.len()) - 1;

/// The tools that are off, one bit each in the order of `app_mcp::TOOLS`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppTools {
    off: u16,
}

impl AppTools {
    pub fn tool(self, tool: usize) -> bool {
        tool < TOOLS.len() && self.off & (1 << tool) == 0
    }

    pub fn any(self) -> bool {
        self.off & BITS != BITS
    }

    #[must_use]
    pub fn with_tool(self, tool: usize, on: bool) -> Self {
        let bit = 1u16.checked_shl(tool as u32).unwrap_or(0) & BITS;
        Self {
            off: if on { self.off & !bit } else { self.off | bit },
        }
    }

    /// Anything damaged reads as off.
    pub(crate) fn parse(value: &Value) -> Self {
        let Some(names) = value.get("off").and_then(Value::as_array) else {
            return Self { off: BITS };
        };
        let off = TOOLS
            .iter()
            .enumerate()
            .filter(|(_, tool)| names.iter().any(|name| name.as_str() == Some(**tool)))
            .fold(0, |bits, (at, _)| bits | (1 << at));
        Self { off }
    }

    pub(crate) fn to_json(self) -> Value {
        let off: Vec<&str> = (0..TOOLS.len())
            .filter(|tool| !self.tool(*tool))
            .map(|tool| TOOLS[tool])
            .collect();
        json!({ "off": off })
    }
}
