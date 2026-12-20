//! Pull request validation and guarded merge command construction.

/// A supported GitHub merge method.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

/// Validates a PR title according to the Electron UI limits.
pub fn title_problem(title: &str) -> Option<&'static str> {
    if title.trim().is_empty() {
        return Some("Give the pull request a title.");
    }
    if title.chars().count() > 256 {
        return Some("Keep the title under 256 characters.");
    }
    if title.chars().any(|c| c.is_control()) {
        return Some("The title cannot contain line breaks or control characters.");
    }
    None
}

/// Validates a PR description.
pub fn body_problem(body: &str) -> Option<&'static str> {
    if body.chars().count() > 20_000 {
        return Some("Keep the description under 20000 characters.");
    }
    if body.contains('\0') {
        return Some("The description cannot contain null characters.");
    }
    None
}

/// Validates an optional base branch name.
pub fn base_problem(base: &str) -> Option<&'static str> {
    if base.is_empty() {
        return None;
    }
    let valid = base
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        && base
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && !base.contains("..")
        && !base.ends_with('/')
        && !base.ends_with(".lock");
    if base.chars().count() > 200 || !valid {
        Some("That is not a valid branch name.")
    } else {
        None
    }
}

/// Parses a confirmed merge command into safe `gh` arguments.
pub fn parse_merge_command(
    command: &str,
    number: u32,
    head_sha: &str,
) -> Result<(Vec<String>, bool), String> {
    let words = if command.trim().is_empty() {
        vec!["gh", "pr", "merge", "<n>", "--squash"]
    } else {
        command.split_whitespace().collect()
    };
    if words.len() < 3 || words[0] != "gh" || words[1] != "pr" || words[2] != "merge" {
        return Err("Use a plain gh pr merge command.".into());
    }
    if number == 0 || number >= 1_000_000_000 {
        return Err("That is not a pull request number.".into());
    }
    let mut flags = Vec::new();
    for word in words
        .into_iter()
        .skip(3)
        .filter(|w| *w != "<n>" && *w != "{n}")
    {
        if !word.starts_with('-')
            || !word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '.'))
        {
            return Err(
                "Use only plain flags in the merge command, like --squash or --admin.".into(),
            );
        }
        if word.starts_with("--repo") || word.starts_with("-R") {
            return Err("Leave out --repo: Dawsha merges the pull request of this session.".into());
        }
        flags.push(word.to_owned());
    }
    let admin = flags.iter().any(|flag| flag == "--admin");
    let mut args = vec!["pr".into(), "merge".into(), number.to_string()];
    args.extend(flags);
    if head_sha.len() == 40
        && head_sha.chars().all(|c| c.is_ascii_hexdigit())
        && !args.iter().any(|a| a.starts_with("--match-head-commit"))
    {
        args.push(format!("--match-head-commit={head_sha}"));
    }
    Ok((args, admin))
}
