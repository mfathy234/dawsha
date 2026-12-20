//! The names Dawsha gives the worktrees and branches it makes for sessions, and the checks that tell its own apart from the user's.

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

const MAX_LABEL_CHARS: usize = 80;
const WORK_ITEM_SLUG_CHARS: usize = 48;

/// Whether a value is a short id: 4 to 12 lower-case letters or digits.
pub fn is_short_id(value: &str) -> bool {
    (4..=12).contains(&value.len()) && value.bytes().all(is_short_byte)
}

fn is_short_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// Whether a label has the shape `item-<digits>` or `pr-<digits>`, optionally followed by lower-case segments.
fn is_item_label(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let [kind, number, rest @ ..] = parts.as_slice() else {
        return false;
    };
    (*kind == "item" || *kind == "pr")
        && !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && rest
            .iter()
            .all(|segment| !segment.is_empty() && segment.bytes().all(is_short_byte))
}

/// Whether a branch is one Dawsha made for a session: `preset/<short>` or `preset/<item label>-<short>`.
pub fn is_preset_branch(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("preset/") else {
        return false;
    };
    match rest.rsplit_once('-') {
        None => is_short_id(rest),
        Some((label, short)) => is_item_label(label) && is_short_id(short),
    }
}

/// Whether a path is a session worktree folder: it ends in `-preset-<short>`.
pub fn is_preset_worktree(value: &str) -> bool {
    value
        .rfind("-preset-")
        .is_some_and(|at| is_short_id(&value[at + "-preset-".len()..]))
}

/// Whether a branch is one Dawsha made for a comparison: `compare/<short>-a` or `compare/<short>-b`.
pub fn is_compare_branch(value: &str) -> bool {
    value
        .strip_prefix("compare/")
        .and_then(|rest| rest.strip_suffix("-a").or_else(|| rest.strip_suffix("-b")))
        .is_some_and(is_short_id)
}

/// Whether a path is one Dawsha made for a comparison side: it ends in `-compare-<short>-a` or `-b`.
pub fn is_compare_worktree(value: &str) -> bool {
    let Some(head) = value
        .strip_suffix("-a")
        .or_else(|| value.strip_suffix("-b"))
    else {
        return false;
    };
    head.rfind("-compare-")
        .is_some_and(|at| is_short_id(&head[at + "-compare-".len()..]))
}

/// Whether a branch belongs to Dawsha, either kind.
pub fn is_own_branch(value: &str) -> bool {
    is_preset_branch(value) || is_compare_branch(value)
}

/// Whether a path belongs to Dawsha, either kind.
pub fn is_own_worktree(value: &str) -> bool {
    is_preset_worktree(value) || is_compare_worktree(value)
}

/// The folder and branch of a session worktree: `<folder>-preset-<short>` and `preset/<label->?<short>`.
pub fn preset_worktree_names(folder: &str, short: &str, label: Option<&str>) -> (String, String) {
    let trimmed = folder.trim_end_matches(['\\', '/']);
    let prefix = match label {
        Some(text) if text.chars().count() <= MAX_LABEL_CHARS && is_item_label(text) => {
            format!("{text}-")
        }
        _ => String::new(),
    };
    (
        format!("{trimmed}-preset-{short}"),
        format!("preset/{prefix}{short}"),
    )
}

/// The branch name for a work item: `item-<id>` and a slug of its title, with accents removed.
pub fn work_item_branch_label(id: u64, title: &str) -> String {
    let folded: String = title
        .nfkd()
        .filter(|character| !is_combining_mark(*character))
        .collect::<String>()
        .to_lowercase();
    let mut slug = String::new();
    let mut pending_dash = false;
    for character in folded.chars() {
        if character.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(character);
        } else {
            pending_dash = true;
        }
    }
    let mut slug: String = slug.chars().take(WORK_ITEM_SLUG_CHARS).collect();
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        format!("item-{id}")
    } else {
        format!("item-{id}-{slug}")
    }
}
