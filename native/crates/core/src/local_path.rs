//! The rule that keeps file calls away from network shares and Windows device names.

use std::path::Path;

/// Returns whether a path stays on this PC, judged from its text alone without any file call.
///
/// Network shares (`\\host`), device names (`\\.\`), `\??\` and verbatim paths that are not a drive
/// are refused with either slash. Relative paths and `\\?\C:\` paths are allowed.
pub fn is_local(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return is_drive(rest) && !rest.split('\\').any(|part| part == "..");
    }
    !text.starts_with(r"\\") && !text.starts_with(r"\??\")
}

fn is_drive(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), None | Some('\\'))
}
