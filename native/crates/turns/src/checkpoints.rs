//! Names of the private git refs that hold each reply's checkpoint and the "before undo" snapshots.

/// Checkpoints kept per session before the oldest are pruned.
pub const MAX_SESSION_CHECKPOINTS: usize = 30;
/// Undo snapshots kept per session before the oldest are pruned.
pub const MAX_SESSION_UNDOS: usize = 10;

/// A session id as Dawsha writes it: letters, digits, `_` and `-`, at most 128 characters.
pub fn safe_session(session_id: &str) -> bool {
    (1..=128).contains(&session_id.len())
        && session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The ref namespace holding one session's checkpoints.
pub fn checkpoint_prefix(session_id: &str) -> String {
    format!("refs/dawsha/checkpoints/{session_id}/")
}

/// The ref namespace holding one session's "before undo" snapshots.
pub fn undo_prefix(session_id: &str) -> String {
    format!("refs/dawsha/undo/{session_id}/")
}

fn is_key(key: &str) -> bool {
    key.len() == 16
        && key
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// The ref for the snapshot taken before one user message; `key` is that message's 16-digit lowercase hex key.
pub fn checkpoint_ref(session_id: &str, key: &str) -> Option<String> {
    (safe_session(session_id) && is_key(key))
        .then(|| format!("{}{key}", checkpoint_prefix(session_id)))
}

/// The ref for a "before undo" snapshot, numbered from 1.
pub fn undo_ref(session_id: &str, number: u64) -> Option<String> {
    (safe_session(session_id) && number >= 1)
        .then(|| format!("{}{number}", undo_prefix(session_id)))
}

/// True when `reference` is a checkpoint ref of this session.
pub fn valid_checkpoint_ref(session_id: &str, reference: &str) -> bool {
    if !safe_session(session_id) {
        return false;
    }
    reference
        .strip_prefix(checkpoint_prefix(session_id).as_str())
        .is_some_and(is_key)
}

/// True when `reference` is an undo snapshot ref of this session.
pub fn valid_undo_ref(session_id: &str, reference: &str) -> bool {
    if !safe_session(session_id) {
        return false;
    }
    reference
        .strip_prefix(undo_prefix(session_id).as_str())
        .is_some_and(|number| {
            number.starts_with(|c: char| ('1'..='9').contains(&c))
                && number.chars().all(|c| c.is_ascii_digit())
        })
}

/// The number after the highest undo snapshot of this session among `refs`.
pub fn next_undo_number(refs: &[String], session_id: &str) -> u64 {
    let prefix = undo_prefix(session_id);
    refs.iter()
        .filter_map(|reference| {
            reference
                .strip_prefix(prefix.as_str())
                .and_then(|number| number.parse::<u64>().ok())
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// The refs to delete so that only the newest `keep` remain; `refs` is ordered oldest first.
pub fn refs_to_prune(refs: &[String], keep: usize) -> &[String] {
    &refs[..refs.len().saturating_sub(keep)]
}

/// The 16-hex-digit key of the user message `message_id`, the same key Dawsha's Electron build derives.
pub fn checkpoint_key(message_id: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(message_id.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
