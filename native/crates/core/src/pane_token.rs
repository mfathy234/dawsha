//! The random secret a pane's program is started with. Its debug text never shows it.

use std::fmt;

/// A pane's 32-byte secret.
#[derive(Clone, PartialEq, Eq)]
pub struct PaneToken([u8; 32]);

impl PaneToken {
    /// Wraps random bytes.
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The bytes, for the protocol.
    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The text the program gets in `DAWSHA_PANE_TOKEN`: 64 hex digits.
    pub fn hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

impl fmt::Debug for PaneToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PaneToken(hidden)")
    }
}
