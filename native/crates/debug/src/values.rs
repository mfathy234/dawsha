//! Caps values sent to the UI (dap/values.ts): the cut never splits a character.

use crate::model::VALUE_BYTES;

/// A value cut to the 4 KB the UI may receive, with whether it was cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CappedValue {
    pub value: String,
    pub truncated: bool,
}

/// Returns the value unchanged when it fits, else its longest prefix of at most 4 KB ending on a character boundary.
pub fn cap_value(value: &str) -> CappedValue {
    if value.len() <= VALUE_BYTES {
        return CappedValue {
            value: value.to_string(),
            truncated: false,
        };
    }
    let mut cut = VALUE_BYTES;
    while !value.is_char_boundary(cut) {
        cut -= 1;
    }
    CappedValue {
        value: value[..cut].to_string(),
        truncated: true,
    }
}
