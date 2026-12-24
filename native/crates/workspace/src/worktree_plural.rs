//! The count-and-noun phrase the worktree messages use, such as "1 ignored file" or "3 commits".

/// `count` followed by the singular or plural noun.
pub fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
