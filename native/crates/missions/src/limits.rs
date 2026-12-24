//! Size limits for mission documents, labels, prompts and plans, shared by planning, the store and the agent bridge.

/// Longest plan document, in characters.
pub const DOCUMENT_CHARS: usize = 64_000;
/// Longest plan document, in UTF-8 bytes.
pub const DOCUMENT_BYTES: usize = 128_000;
/// Longest short label (title, repository, milestone, path).
pub const LABEL_CHARS: usize = 2_000;
/// Longest free text (task description, constraints, criteria).
pub const TEXT_CHARS: usize = 16_000;
/// Largest serialized plan, in UTF-16 units as the Dawsha 1 check counted them.
pub const PLAN_CHARS: usize = 1_000_000;
/// Largest prompt sent to a worker, in UTF-16 units.
pub const PROMPT_CHARS: usize = 1_500_000;
/// Largest verification command, in characters.
pub const VERIFY_COMMAND_CHARS: usize = 300;

/// Length in UTF-16 code units, which is what JavaScript's `string.length` reports.
pub fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The longest prefix of `text` whose UTF-16 length is at most `max`, cut on a character boundary.
pub fn truncate_utf16(text: &str, max: usize) -> &str {
    let mut used = 0;
    for (index, c) in text.char_indices() {
        used += c.len_utf16();
        if used > max {
            return &text[..index];
        }
    }
    text
}
