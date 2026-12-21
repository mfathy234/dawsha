//! Compiled patterns, built on first use. A pattern that fails to compile matches nothing.

use regex::Regex;
use std::sync::LazyLock;

/// A pattern compiled on first use; `None` when it does not compile.
pub type Pattern = LazyLock<Option<Regex>>;

/// Whether the pattern matches somewhere in `text`.
pub fn is_match(pattern: &Pattern, text: &str) -> bool {
    pattern.as_ref().is_some_and(|re| re.is_match(text))
}
